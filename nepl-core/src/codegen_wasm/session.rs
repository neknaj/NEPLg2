//! 検査が完了した直近の Wasm から、関数本体の命令列を再利用する。
//! 公開宣言の有無に依存しない。同じセッション内の HIR と型表を直接比較し、
//! モジュールの各節と静的データは現在のプログラムから構築する。

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use wasm_encoder::{Encode, Function, Instruction, ValType};

use crate::compiler::{BuildProfile, CompileTarget};
use crate::hir::{HirFunction, HirModule};
use crate::types::TypeCtx;

use super::aggregate_frame::Allocation;
use super::string_data::{StringDataLayout, StringUses};

type Signatures = BTreeMap<(Vec<ValType>, Vec<ValType>), u32>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Mode {
    pub target: CompileTarget,
    pub profile: BuildProfile,
    pub test_mode: bool,
}

/// 同一セッション内の累計。失敗した生成処理は含めない。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WasmCodeStats {
    pub builds: usize,
    pub reused: usize,
    pub emitted: usize,
    pub reused_bytes: usize,
}

/// 検証済みの一世代だけを保持する。外部から命令列を登録する API は提供しない。
#[derive(Debug, Default)]
pub struct WasmCodeCache {
    last: Option<VerifiedModule>,
    stats: WasmCodeStats,
}

#[derive(Debug)]
struct VerifiedModule {
    mode: Mode,
    types: TypeCtx,
    hir: HirModule,
    links: Links,
    bodies: Vec<Body>,
}

#[derive(Debug, PartialEq, Eq)]
struct Links {
    functions: BTreeMap<String, u32>,
    signatures: Signatures,
    operations: Operations,
}

/// 関数番号順に、直接呼び出しを置換する命令の符号列を保持する。
/// 置換の追加と削除も、同じ番号の命令が変わった場合と同様に扱う。
#[derive(Debug, Default, PartialEq, Eq)]
struct Operations {
    entries: Vec<(u32, Range<usize>)>,
    bytes: Vec<u8>,
}

impl Operations {
    fn new(operations: &BTreeMap<u32, Instruction<'static>>) -> Self {
        let mut entries = Vec::with_capacity(operations.len());
        let mut bytes = Vec::with_capacity(operations.len());
        for (&index, operation) in operations {
            let start = bytes.len();
            operation.encode(&mut bytes);
            entries.push((index, start..bytes.len()));
        }
        Self { entries, bytes }
    }

    fn get(&self, index: u32) -> Option<&[u8]> {
        let position = self.entries.binary_search_by_key(&index, |entry| entry.0).ok()?;
        Some(&self.bytes[self.entries[position].1.clone()])
    }
}

#[derive(Debug)]
struct Body {
    source_index: usize,
    allocation: Allocation,
    strings: StringUses,
    direct_calls: Vec<u32>,
    function: Function,
}

/// 再利用する関数は前世代の同じ位置にある。検証前は今回の HIR の添字だけを記録する。
enum PendingBody {
    Reuse(usize),
    Emit(Body),
}

/// 古い結果を参照しながら新しい結果を構築する。検証が完了するまで公開しない。
pub(crate) struct Emission<'a> {
    cache: &'a mut WasmCodeCache,
    mode: Mode,
    compatible: bool,
    links: Option<Links>,
    operations: Operations,
    same_operations: bool,
    bodies: Vec<PendingBody>,
    hits: usize,
    reused_bytes: usize,
}

impl WasmCodeCache {
    pub fn stats(&self) -> WasmCodeStats {
        self.stats
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn begin(&mut self, mode: Mode) -> Emission<'_> {
        Emission {
            cache: self,
            mode,
            compatible: false,
            links: None,
            operations: Operations::default(),
            same_operations: false,
            bodies: Vec::new(),
            hits: 0,
            reused_bytes: 0,
        }
    }
}

impl Emission<'_> {
    /// 索引番号は関数本体に埋め込む。直接呼び出しを算術命令へ置換する場合は、
    /// 呼び出し先の本体だけが変わっても呼び出し元の命令列を再生成する。
    pub(super) fn check_links(
        &mut self,
        types: &TypeCtx,
        functions: &BTreeMap<String, u32>,
        signatures: &Signatures,
        operations: &BTreeMap<u32, Instruction<'static>>,
    ) {
        self.operations = Operations::new(operations);
        self.compatible = self.cache.last.as_ref().is_some_and(|last| {
            last.mode == self.mode
                && last.links.functions == *functions
                && last.links.signatures == *signatures
                && types.same_codegen_types(&last.types)
        });
        self.same_operations = self.cache.last.as_ref()
            .is_some_and(|last| last.links.operations == self.operations);
    }

    pub(super) fn finish_links(
        &mut self,
        functions: BTreeMap<String, u32>,
        signatures: Signatures,
    ) {
        self.links = Some(Links {
            functions,
            signatures,
            operations: core::mem::take(&mut self.operations),
        });
    }

    pub(super) fn reuse(
        &mut self,
        index: usize,
        function: &HirFunction,
        allocation: Allocation,
        strings: &mut StringDataLayout<'_>,
    ) -> Option<(&Function, bool)> {
        if !self.compatible {
            return None;
        }
        let last = self.cache.last.as_ref()?;
        let body = last.bodies.get(self.bodies.len())?;
        let previous = last.hir.functions.get(body.source_index)?;
        if allocation != body.allocation
            || (!self.same_operations && body.direct_calls.iter().any(|&target| {
                last.links.operations.get(target) != self.operations.get(target)
            }))
            || !function.same_codegen_input(previous)
            || !strings.replay(&body.strings, &last.hir.string_literals)
        {
            return None;
        }
        self.hits += 1;
        self.reused_bytes += body.function.byte_len();
        self.bodies.push(PendingBody::Reuse(index));
        // すべての利用箇所がキャッシュにある場合も、区画の管理関数を出力する。
        let uses_stack = matches!(
            allocation,
            Allocation::Runtime(runtime) if body.direct_calls.contains(&runtime.enter)
        );
        Some((&body.function, uses_stack))
    }

    pub(super) fn store(
        &mut self,
        source_index: usize,
        allocation: Allocation,
        strings: StringUses,
        direct_calls: Vec<u32>,
        function: Function,
    ) {
        self.bodies.push(PendingBody::Emit(Body {
            source_index,
            allocation,
            strings,
            direct_calls,
            function,
        }));
    }

    pub(crate) fn publish(self, types: TypeCtx, hir: HirModule) {
        let Some(links) = self.links else { return };
        let stats = &mut self.cache.stats;
        stats.builds = stats.builds.saturating_add(1);
        stats.reused = stats.reused.saturating_add(self.hits);
        stats.emitted = stats.emitted.saturating_add(self.bodies.len() - self.hits);
        stats.reused_bytes = stats.reused_bytes.saturating_add(self.reused_bytes);
        // 検証に成功した時点で初めて旧世代から本体を移す。失敗時は旧世代がそのまま残る。
        let mut previous = self.cache.last.take()
            .map(|last| last.bodies)
            .unwrap_or_default()
            .into_iter();
        let bodies = self.bodies.into_iter()
            .map(|pending| {
                let prior = previous.next();
                match pending {
                    PendingBody::Emit(body) => body,
                    PendingBody::Reuse(source_index) => {
                        let mut body = prior.expect("reused body was read from this position");
                        body.source_index = source_index;
                        body
                    }
                }
            })
            .collect();
        self.cache.last = Some(VerifiedModule {
            mode: self.mode,
            types,
            hir,
            links,
            bodies,
        });
    }
}

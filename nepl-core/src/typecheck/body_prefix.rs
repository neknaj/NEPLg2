//! 全宣言の登録後、利用側の最初の関数に至るまでの型検査結果を一世代だけ保持する。
//! 型番号、文字列番号、捕捉のある局所関数と構築子は相互に参照するため、一括して復元する。

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use super::env::Env;
use super::function_boundaries::Plan as FunctionBoundaries;
use super::type_expr::{LabelEnv, StringTable};
use crate::ast::Module;
use crate::compiler::{CompileStageNow, CompileStageTimings};
use crate::diagnostic::{Diagnostic, Severity};
use crate::hir::HirFunction;
use crate::source_map::SourceMap;
use crate::types::TypeCtx;

mod source;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BodyPrefixStats {
    pub hits: usize,
    pub stores: usize,
    pub checked_functions: usize,
    pub reused_functions: usize,
    pub retained_functions: usize,
    pub retained_items: usize,
}

#[derive(Debug)]
struct Input {
    module: Module,
    root_text: String,
    declarations: Env,
    types: TypeCtx,
    boundaries: FunctionBoundaries,
}

#[derive(Debug)]
pub(crate) struct CheckedBodies {
    input: Box<Input>,
    types: TypeCtx,
    strings: StringTable,
    functions: Vec<HirFunction>,
    raw_memory_ops: Vec<Option<crate::effects::RawMemoryOp>>,
    constructors: BTreeMap<String, HirFunction>,
    diagnostics: Vec<Diagnostic>,
    checked: usize,
    pub(crate) reused: bool,
}

impl CheckedBodies {
    /// 検査済みの先頭部分を単相化の入力から受け取る。実体化は借用した定義から行う。
    pub(crate) fn retention_target(&mut self) -> (usize, &mut Vec<HirFunction>) {
        (self.raw_memory_ops.len(), &mut self.functions)
    }

    pub(crate) fn complete(&self) -> bool {
        self.functions.len() == self.raw_memory_ops.len()
    }

    pub(crate) fn count_retained(&self, stats: &mut BodyPrefixStats) {
        stats.retained_functions = self.functions.len() + self.constructors.len();
        stats.retained_items = self.input.module.root.items.len();
    }
}

/// 同一セッションの正常終了時にだけ次回の候補に移す。外部ファイルからは構築しない。
pub(crate) struct BodySession<'a> {
    pub slot: &'a mut Option<Box<CheckedBodies>>,
    pub stats: &'a mut BodyPrefixStats,
    pub timings: Option<(&'a mut CompileStageTimings, CompileStageNow)>,
}

/// ソースと AST の一致は宣言の登録前に確認する。型・宣言表の一致を確認するまで
/// 検査済みの関数本体を取り出さない。
pub(super) struct PreparedBodies<'a, 'm> {
    session: BodySession<'a>,
    previous: Option<Box<CheckedBodies>>,
    module: &'m Module,
    text: &'m str,
    first_root: usize,
    preceding_functions: usize,
    lookup_ms: Option<f64>,
}

pub(super) struct BodyPlan<'a> {
    session: BodySession<'a>,
    boundary: usize,
    capture: Option<Box<Input>>,
    diagnostic_start: usize,
    checked: usize,
}

impl<'a> BodySession<'a> {
    fn start(&self) -> Option<f64> {
        self.timings.as_ref().map(|(_, now)| now())
    }

    fn finish(&mut self, stage: &'static str, start: Option<f64>) {
        if let (Some(start), Some((timings, now))) = (start, self.timings.as_mut()) {
            timings.record(stage, now() - start);
        }
    }

    pub(super) fn prepare<'m>(
        self,
        module: &'m Module,
        sources: Option<&'m SourceMap>,
    ) -> Option<PreparedBodies<'a, 'm>> {
        let previous = self.slot.take();
        let sources = sources?;
        let (first_root, span) = source::boundary(module, sources)?;
        let text = sources.get(span.file_id)?;
        text.get(span.start as usize..span.end as usize)?;
        // 初回は候補がない。構文木の照合と宣言表の照合だけを検索時間に含める。
        let mut lookup_ms = None;
        let previous = previous.and_then(|prior| {
            let start = self.start();
            let same = prior.input.matches_source(module, text, first_root);
            lookup_ms = start.zip(self.start()).map(|(start, end)| end - start);
            same.then_some(prior)
        });
        Some(PreparedBodies {
            session: self, previous, module, text, first_root, preceding_functions: 0, lookup_ms,
        })
    }
}

impl<'a> PreparedBodies<'a, '_> {
    /// 編集可能な関数の直前を、元の文の位置から有効な関数列の境界へ移す。
    /// 条件や同じ宣言の再取り込みで除外した関数は数えない。
    pub(super) fn include_function(&mut self, item: usize) {
        if item < self.first_root {
            self.preceding_functions += 1;
        }
    }

    pub(super) fn boundary_inputs(&self) -> (usize, Option<&FunctionBoundaries>) {
        (self.preceding_functions, self.previous.as_ref().map(|prior| &prior.input.boundaries))
    }

    pub(super) fn begin(
        self,
        boundaries: FunctionBoundaries,
        env: &Env,
        ctx: &mut TypeCtx,
        strings: &mut StringTable,
        functions: &mut Vec<HirFunction>,
        constructors: &mut BTreeMap<String, HirFunction>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<BodyPlan<'a>> {
        if self.preceding_functions == 0 || !ctx.at_snapshot_boundary()
            || diagnostics.iter().any(|d| d.severity == Severity::Error)
        {
            return None;
        }
        let Self {
            mut session, previous, module, text, preceding_functions, lookup_ms, ..
        } = self;
        let start = lookup_ms.and_then(|elapsed| session.start().map(|now| now - elapsed));
        let matched = previous.filter(|prior| {
            let input = &prior.input;
            input.boundaries.same_dependencies(&boundaries, module.root.span.file_id.0)
                && env == &input.declarations && ctx.same_codegen_types(&input.types)
        });
        session.finish("typecheck_body_lookup", start);
        let diagnostic_start = diagnostics.len();
        let start = session.start();
        let capture = if let Some(mut prior) = matched {
            *ctx = prior.types.clone();
            *strings = prior.strings.clone();
            *functions = core::mem::take(&mut prior.functions);
            // 全定義を使って再確認するメモリ操作は、確認前の候補から判定し直す。
            for (function, &operation) in functions.iter_mut().zip(&prior.raw_memory_ops) {
                function.raw_memory_op = operation;
            }
            *constructors = prior.constructors.clone();
            diagnostics.extend_from_slice(&prior.diagnostics);
            session.stats.reused_functions += prior.checked;
            prior.reused = true;
            *session.slot = Some(prior);
            session.finish("typecheck_body_restore", start);
            None
        } else {
            let input = Box::new(Input {
                module: module.clone(),
                root_text: String::from(text),
                declarations: env.clone(),
                types: ctx.clone(),
                boundaries,
            });
            session.finish("typecheck_body_capture", start);
            Some(input)
        };
        Some(BodyPlan {
            session, boundary: preceding_functions, capture, diagnostic_start, checked: 0,
        })
    }
}

impl BodyPlan<'_> {
    pub(super) fn boundary(&self) -> usize {
        self.boundary
    }

    /// 検査済みの範囲では各関数の名前解決と型パラメータのスコープ復元も省く。
    pub(super) fn first_unchecked(&self) -> usize {
        if self.capture.is_some() { 0 } else { self.boundary }
    }

    pub(super) fn checked_function(&mut self) {
        self.checked += 1;
        self.session.stats.checked_functions += 1;
    }

    pub(super) fn record(
        &mut self,
        env: &Env,
        ctx: &TypeCtx,
        labels: &LabelEnv,
        strings: &StringTable,
        functions: &[HirFunction],
        constructors: &BTreeMap<String, HirFunction>,
        diagnostics: &[Diagnostic],
    ) {
        let Some(input) = self.capture.take() else { return };
        let diagnostics = &diagnostics[self.diagnostic_start..];
        if self.checked == 0 || !ctx.at_snapshot_boundary() || labels.has_import_diagnostics()
            || diagnostics.iter().any(|d| d.severity == Severity::Error)
            || env != &input.declarations
        {
            return;
        }
        let start = self.session.start();
        *self.session.slot = Some(Box::new(CheckedBodies {
            input,
            types: ctx.clone(),
            strings: strings.clone(),
            functions: Vec::new(),
            raw_memory_ops: functions.iter().map(|f| f.raw_memory_op).collect(),
            constructors: constructors.clone(),
            diagnostics: diagnostics.to_vec(),
            checked: self.checked,
            reused: false,
        }));
        self.session.finish("typecheck_body_store", start);
    }
}

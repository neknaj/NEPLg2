//! 宣言が一意に決まる純粋な直接呼び出しの検査。配布時と利用時に同じ規則を用いる。

use alloc::vec;
use core::cell::OnceCell;

use crate::ast::Effect;
use crate::effects::{RawBodyMemoryOp, RawMemoryOp, WasmRawBodyMemoryOp};
use crate::resource::model::{
    Place, PlaceProjection, PlaceRoot, RawAddressViewKind, RawBodyKind, ResourceOffset, ResourceOp,
    ResourceTerminator,
};
use crate::span::Span;

use super::*;

pub(super) struct Targets<'a> {
    pub(super) types: &'a TypeCtx,
    sources: &'a SourceMap,
    files: Option<&'a [Option<MatchedFile<'a>>]>,
    module: &'a ResourceModule,
    names: OnceCell<BTreeMap<&'a str, Option<usize>>>,
}

impl Targets<'_> {
    /// 呼び出し側に記録されたシンボルそのものから宣言を引く。位置情報を取り除いた
    /// シンボルが一致しても、別のファイルや別のオーバーロードには対応付けない。
    pub(super) fn index(&self, name: &str) -> Option<usize> {
        let module = self.module;
        let names = self.names.get_or_init(|| {
            let mut names = BTreeMap::new();
            for (index, function) in module.functions.iter().enumerate() {
                names.entry(function.name.as_str()).and_modify(|v| *v = None).or_insert(Some(index));
            }
            names
        });
        names.get(name).copied().flatten()
    }

    pub(super) fn resolve(
        &self,
        name: &str,
        args: &[Place],
        output: &Place,
    ) -> Option<(usize, Span, Cow<'_, str>)> {
        let index = self.index(name)?;
        let function = &self.module.functions[index];
        if function.effect != Effect::Pure
            || !function.type_params.is_empty()
            || function.params.len() != args.len()
            || !self.types.same_type(output.ty, function.result)
            || function.params.iter().zip(args).any(|(param, arg)| !self.types.same_type(param.ty, arg.ty))
        {
            return None;
        }
        let span = function.span;
        // 配布時は仮想パスで記録する。利用時は本文・権限・依存先を照合した
        // ファイルに限り、対応する配布時のパスを呼び出し先の記録と比較する。
        let path = match self.files {
            Some(files) => Cow::Borrowed(files.get(span.file_id.0 as usize)?.as_ref()?.path),
            None => canonical_path(self.sources.path(span.file_id)?.as_str()),
        };
        path.starts_with("/stdlib/").then_some((index, span, path))
    }

    /// 呼び出し先が仮引数に変位を加えた値をそのまま返す場合は、基点と変位を
    /// 実引数に対応付ける。呼び出し先の一時変数を呼び出し側の番号で解釈しない。
    pub(super) fn returns_offset(
        &self,
        index: usize,
        args: &[Place],
        source: &Place,
    ) -> bool {
        let function = &self.module.functions[index];
        let [block] = function.blocks.as_slice() else { return false };
        let ResourceTerminator::Return { value: Some(value), .. } = &block.terminator else {
            return false;
        };
        if !self.types.same_type(value.ty, self.types.i32())
            || !self.types.same_type(source.ty, self.types.i32())
        {
            return false;
        }
        let Some(base) = block.ops.iter().rev().find_map(|op| match op {
            ResourceOp::RawAddressView {
                source, target, kind: RawAddressViewKind::Offset, ..
            } if target == value => Some(source),
            _ => None,
        }) else { return false };
        let actual = |root: &PlaceRoot| {
            let local = block.ops.iter().find_map(|op| match op {
                ResourceOp::Read { source, output, .. } if &output.root == root => Some(source),
                _ => None,
            })?;
            let index = function.params.iter().position(|p| !p.mutable && &p.place == local)?;
            args.get(index)
        };
        if !actual(&base.root).is_some_and(|arg| arg.root == source.root) {
            return false;
        }
        let [PlaceProjection::StorageOffset(inner)] = base.projections.as_slice() else {
            return false;
        };
        let [PlaceProjection::StorageOffset(outer)] = source.projections.as_slice() else {
            return false;
        };
        match (inner, outer) {
            (ResourceOffset::Known(a), ResourceOffset::Known(b)) => a == b,
            (ResourceOffset::Symbolic { place: a }, ResourceOffset::Symbolic { place: b }) => {
                actual(&a.root) == Some(b.as_ref())
            }
            // ローカルな式の値が呼び出し元で不明な場合、変位から範囲を推論しない。
            (ResourceOffset::Unknown | ResourceOffset::Symbolic { .. }, ResourceOffset::Unknown) => true,
            _ => false,
        }
    }

    /// 呼び出し位置の操作権限と、対応する Wasm 本体の命令を検査した証拠を両方要求する。
    /// 所有権を移す関数、任意長の領域を操作する関数、外部関数はこの範囲に含めない。
    pub(super) fn admits_scalar_memory_op(
        &self,
        index: usize,
        span: Span,
        operation: RawMemoryOp,
    ) -> bool {
        use WasmRawBodyMemoryOp as Wasm;
        let (wasm, arity, result) = match operation {
            RawMemoryOp::Load | RawMemoryOp::LoadU8 => (Wasm::Load, 1, self.types.i32()),
            RawMemoryOp::Store | RawMemoryOp::StoreU8 => (Wasm::Store, 2, self.types.unit()),
            RawMemoryOp::MemorySize => (Wasm::MemorySize, 0, self.types.i32()),
            RawMemoryOp::MemoryGrow => (Wasm::MemoryGrow, 1, self.types.i32()),
            _ => return false,
        };
        let function = &self.module.functions[index];
        let [block] = function.blocks.as_slice() else { return false };
        block.ops.is_empty()
            && matches!(block.terminator, ResourceTerminator::RawBody { kind: RawBodyKind::Wasm, .. })
            && function.params.len() == arity
            && function.params.iter().all(|p| self.types.same_type(p.ty, self.types.i32()))
            && self.types.same_type(function.result, result)
            && self.sources.raw_memory_operation_boundary_allowed_at(span, operation)
            && self.sources.raw_body_memory_operation_boundary_allowed_at(
                function.span, RawBodyMemoryOp::Wasm(wasm),
            )
    }
}

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "none")))]
pub(super) fn checked<T, U>(
    context: &ResourceSummaryValueCacheContext,
    sources: &SourceMap,
    module: &ResourceModule,
    types: &TypeCtx,
    candidate: impl FnMut(usize, &ResourceFunction) -> Option<T>,
    accept: impl FnMut(T, Vec<u8>) -> Option<U>,
) -> Vec<Option<U>> {
    checked_with_files(context, sources, module, types, None, candidate, accept)
}

/// 候補のない関数では命令列を生成しない。呼び出し先の索引も必要な場合にだけ構築する。
pub(super) fn checked_with_files<T, U>(
    context: &ResourceSummaryValueCacheContext,
    sources: &SourceMap,
    module: &ResourceModule,
    types: &TypeCtx,
    files: Option<&[Option<MatchedFile<'_>>]>,
    mut candidate: impl FnMut(usize, &ResourceFunction) -> Option<T>,
    mut accept: impl FnMut(T, Vec<u8>) -> Option<U>,
) -> Vec<Option<U>> {
    let targets = Targets { types, sources, files, module, names: OnceCell::new() };
    let mut results = Vec::with_capacity(module.functions.len());
    let mut seen = BTreeMap::new();
    let mut calls = Vec::new();
    for (index, function) in module.functions.iter().enumerate() {
        let span = function.span;
        if let Some(previous) = seen.insert((span.file_id.0, span.start, span.end), index) {
            results[previous] = None;
            results.push(None);
            continue;
        }
        let result = candidate(index, function).and_then(|input| {
            context.source_capability_policy_hash_for_function(function)?;
            let (body, dependencies) = leaf::with_targets(types, function, Some(&targets))?;
            let result = accept(input, body)?;
            if !dependencies.is_empty() {
                calls.push((index, dependencies));
            }
            Some(result)
        });
        results.push(result);
    }
    if !calls.is_empty() {
        require_verified_targets(&mut results, calls);
    }
    results
}

/// 検査済みの末端から逆辺を一度ずつ処理する。未検査の依存先や循環に到達する
/// 関数では、残りの依存数が 0 にならないため、通常の初期化検査を行う。
fn require_verified_targets<T>(results: &mut [Option<T>], calls: Vec<(usize, Vec<usize>)>) {
    let mut remaining = vec![0usize; results.len()];
    let mut users = vec![Vec::new(); results.len()];
    for (caller, targets) in calls {
        remaining[caller] = targets.len();
        for target in targets {
            users[target].push(caller);
        }
    }
    let mut ready: Vec<_> = results.iter().enumerate().filter_map(|(index, result)| {
        (result.is_some() && remaining[index] == 0).then_some(index)
    }).collect();
    while let Some(target) = ready.pop() {
        for &caller in &users[target] {
            remaining[caller] -= 1;
            if remaining[caller] == 0 && results[caller].is_some() {
                ready.push(caller);
            }
        }
    }
    for (result, count) in results.iter_mut().zip(remaining) {
        if count > 0 {
            *result = None;
        }
    }
}

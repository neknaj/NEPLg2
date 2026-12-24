use alloc::vec::Vec;

use crate::types::TypeCtx;

use super::borrow_check::ResourceBorrowCheckEngine;
use super::borrow_state::BorrowTable;
use super::function_alias::FunctionAliasTable;
use super::model::{PlaceProjection, ResourceFunction, ResourceModule, ResourceTerminator};
use super::place_utils::place_suffix_after_prefix;
use super::report::ResourceBorrowCheckDeferred;
use super::summary::{BorrowReturnPath, BorrowTokenReturnSummary, BorrowTokenReturnSummaryIndex};

pub(super) fn compute_borrow_token_return_summaries(
    module: &ResourceModule,
    types: &TypeCtx,
) -> Vec<BorrowTokenReturnSummary> {
    let mut summaries = Vec::new();
    for _ in 0..=module.functions.len() {
        let mut next = Vec::new();
        let summary_index = BorrowTokenReturnSummaryIndex::new(&summaries);
        for function in &module.functions {
            if function.params.is_empty()
                || (function.result == types.unit() && function.effect == crate::ast::Effect::Pure)
                || function.result == types.never()
            {
                continue;
            }
            let paths = borrow_return_paths(function, &summary_index, types);
            if !paths.is_empty() {
                next.push(BorrowTokenReturnSummary {
                    function: function.name.clone(),
                    paths,
                });
            }
        }
        if next == summaries {
            return summaries;
        }
        summaries = next;
    }
    summaries
}

/// 各仮引数を起点に一度の走査で借用の経路を求める。構造体を分解して
/// 組み直す関数では、入力と出力で同じ参照が異なる位置に現れる。
fn borrow_return_paths(
    function: &ResourceFunction,
    summaries: &BorrowTokenReturnSummaryIndex<'_>,
    types: &TypeCtx,
) -> Vec<BorrowReturnPath> {
    let mut engine = ResourceBorrowCheckEngine {
        function: function.name.as_str(),
        types,
        effect: function.effect,
        summaries,
        parameter_names: function
            .params
            .iter()
            .map(|param| param.name.clone())
            .collect(),
        diagnostics: Vec::new(),
        deferred: ResourceBorrowCheckDeferred::default(),
    };
    let mut borrows = BorrowTable::for_parameters(function);
    let mut function_aliases = FunctionAliasTable::default();
    let mut paths = Vec::new();
    for block in &function.blocks {
        engine.check_ops_with_terminator(
            &mut borrows,
            &mut function_aliases,
            &block.ops,
            Some(&block.terminator),
        );
        if let ResourceTerminator::Return { value, .. } = &block.terminator {
            for binding in borrows.bindings() {
                let Some(parameter) = binding.parameter else {
                    continue;
                };
                let Some(input) =
                    place_suffix_after_prefix(&binding.source, &function.params[parameter].place)
                else {
                    continue;
                };
                let (destination, output) =
                    if binding.token.projections.contains(&PlaceProjection::Deref) {
                        let Some((index, path)) =
                            function.params.iter().enumerate().find_map(|(i, param)| {
                                place_suffix_after_prefix(&binding.token, &param.place)
                                    .map(|path| (i, path))
                            })
                        else {
                            continue;
                        };
                        (Some(index), path)
                    } else {
                        let Some(path) = value
                            .as_ref()
                            .and_then(|result| place_suffix_after_prefix(&binding.token, result))
                        else {
                            continue;
                        };
                        (None, path)
                    };
                paths.push(BorrowReturnPath {
                    destination,
                    reborrowed: binding.reborrowed,
                    replaces: destination.is_some() && borrows.was_overwritten(&binding.token),
                    parameter,
                    input,
                    input_ty: binding.source.ty,
                    output,
                    output_ty: binding.token.ty,
                    mutable: binding.kind == super::model::BorrowKind::Unique,
                });
            }
        }
    }
    paths.sort_unstable();
    paths.dedup();
    paths
}

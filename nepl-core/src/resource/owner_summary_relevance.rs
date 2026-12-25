extern crate alloc;

use alloc::vec::Vec;

use super::model::{Place, ResourceFunction, ResourceModule};
use super::owner_summary_i32_leaf::{can_carry_raw_owner, raw_i32_owner_leaf_places};
use super::owner_summary_leaf::owner_leaf_places;
use super::summary_dependency::ResourceSummaryDependencyGraph;
use crate::types::TypeCtx;

/// 所有権の要約を計算する関数を選ぶ。
///
/// 引数と戻り値の型に加え、領域の確保やメモリ操作を起点に呼び出し元をたどる。
/// これにより、引数と戻り値がスカラー型だけの中継関数も検査できる。
pub(super) fn owner_summary_relevant_functions(
    module: &ResourceModule,
    types: &TypeCtx,
    dependency_graph: &ResourceSummaryDependencyGraph,
) -> Vec<bool> {
    let direct = module
        .functions
        .iter()
        .enumerate()
        .map(|(function_index, function)| {
            owner_summary_relevant_function(types, function, dependency_graph, function_index)
        })
        .collect();
    dependency_graph.include_owner_callers(direct)
}

fn owner_summary_relevant_function(
    types: &TypeCtx,
    function: &ResourceFunction,
    dependency_graph: &ResourceSummaryDependencyGraph,
    function_index: usize,
) -> bool {
    function_signature_carries_owner_summary_facts(types, function)
        || dependency_graph.has_direct_owner_summary_op(function_index)
}

fn function_signature_carries_owner_summary_facts(
    types: &TypeCtx,
    function: &ResourceFunction,
) -> bool {
    let can_forward_owner = |place: &Place| {
        place_type_has_owner_leaf(types, place)
            || raw_i32_owner_leaf_places(types, place).iter().any(|leaf| {
                !leaf.suffix.is_empty() && can_carry_raw_owner(types, place, &leaf.suffix)
            })
    };
    if function.params.iter().any(|param| can_forward_owner(&param.place)) {
        return true;
    }
    let output = Place::local("__return".into(), function.result);
    place_type_has_owner_leaf(types, &output)
        || (function.params.iter().any(|param| {
            matches!(types.get_ref(types.resolve_id(param.ty)), crate::types::TypeKind::I32)
        }) && can_forward_owner(&output))
}

fn place_type_has_owner_leaf(types: &TypeCtx, place: &Place) -> bool {
    !owner_leaf_places(types, place).is_empty()
}

#[cfg(test)]
#[path = "owner_summary_relevance_tests.rs"]
mod tests;

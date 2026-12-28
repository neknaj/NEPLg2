extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId};

use super::collection_slot_owner_carrier::type_carries_collection_slot_owner;
use super::collection_slot_storage_carrier::type_can_carry_collection_slot_storage;
use super::collection_slot_summary_build_ops::collect_summary_ops_from_ops;
use super::collection_slot_summary_build_state::CollectionSlotSummaryBuildState;
use super::collection_slot_summary_build_value_cache::{
    preseed_collection_slot_lifecycle_summaries_from_value_cache,
    record_resource_summary_value_cache_candidates,
};
use super::collection_slot_summary_model::{
    CollectionSlotLifecycleFunctionSummary, CollectionSlotLifecycleFunctionSummaryIndex,
    CollectionSlotLifecycleReturnPath,
};
use super::collection_slot_summary_relevance::collection_slot_summary_relevant_functions;
use super::collection_slot_summary_return_build::collect_return_facts_from_terminator;
use super::initialized::ResourceCheckEngine;
#[cfg(test)]
use super::initialized_alias_flow::RawCellAddressReturnSummary;
use super::initialized_alias_flow::RawCellAddressReturnSummaryIndex;
#[cfg(test)]
use super::initialized_scalar_flow::I32ScalarReturnSummary;
use super::initialized_scalar_flow::I32ScalarReturnSummaryIndex;
#[cfg(test)]
use super::initialized_summary::RawCellInitializationFunctionSummary;
use super::initialized_summary::RawCellInitializationFunctionSummaryIndex;
use super::model::{ResourceCallTarget, ResourceFunction, ResourceModule, ResourceOp};
use super::owner_summary_type_params::owner_summary_type_params;
use super::report::ResourceCheckDeferred;
use super::resource_summary_value_cache::{
    ResourceSummaryValueCache, ResourceSummaryValueCacheContext,
};
use super::summary_dependency::ResourceSummaryDependencyGraph;
use super::summary_index::SummaryNameIndex;
use super::summary_limit::{ResourceSummaryKind, ResourceSummaryLimit};
use super::summary_worklist::SummaryWorklist;
use super::timing::{ResourceFunctionTimer, ResourceStageTimer};

mod relocation;
pub(super) use relocation::initial_relocations;

/// 要約の不動点計算の間、関数の署名、命令列、型表は固定である。
/// 呼び出し先から得た要約は更新されるため、ここには含めない。
#[derive(Clone, Default)]
pub(super) struct SlotInputs {
    direct: Option<(bool, bool)>,
    type_params: Option<Vec<TypeId>>,
}

impl SlotInputs {
    pub(super) fn type_params(&mut self, types: &TypeCtx, function: &ResourceFunction) -> Vec<TypeId> {
        self.type_params.get_or_insert_with(|| owner_summary_type_params(types, function)).clone()
    }
}

#[cfg(test)]
pub(super) fn compute_collection_slot_lifecycle_function_summaries(
    module: &ResourceModule,
    types: &TypeCtx,
    raw_alias_summaries: &[RawCellAddressReturnSummary],
    i32_scalar_summaries: &[I32ScalarReturnSummary],
    raw_init_summaries: &[RawCellInitializationFunctionSummary],
    summary_value_cache: Option<&mut ResourceSummaryValueCache>,
    summary_value_cache_context: Option<&ResourceSummaryValueCacheContext>,
) -> Vec<CollectionSlotLifecycleFunctionSummary> {
    let dependency_graph = ResourceSummaryDependencyGraph::build(module);
    let return_flow_facts = super::initialized_summary::ReturnFlowFacts::new(module, types);
    compute_collection_slot_lifecycle_function_summaries_with_recomputations(
        module,
        types,
        &RawCellAddressReturnSummaryIndex::new(raw_alias_summaries),
        &I32ScalarReturnSummaryIndex::new(i32_scalar_summaries),
        &RawCellInitializationFunctionSummaryIndex::with_flow_facts(
            super::summary_index::SummaryIndex::new(raw_init_summaries),
            &return_flow_facts,
        ),
        &dependency_graph,
        summary_value_cache,
        summary_value_cache_context,
    )
    .unwrap()
    .0
}

pub(super) fn compute_collection_slot_lifecycle_function_summaries_with_recomputations(
    module: &ResourceModule,
    types: &TypeCtx,
    raw_alias_summary_index: &RawCellAddressReturnSummaryIndex<'_>,
    i32_scalar_summary_index: &I32ScalarReturnSummaryIndex<'_>,
    raw_init_summary_index: &RawCellInitializationFunctionSummaryIndex<'_>,
    dependency_graph: &ResourceSummaryDependencyGraph,
    mut summary_value_cache: Option<&mut ResourceSummaryValueCache>,
    summary_value_cache_context: Option<&ResourceSummaryValueCacheContext>,
) -> Result<(Vec<CollectionSlotLifecycleFunctionSummary>, usize), ResourceSummaryLimit> {
    let mut summaries = Vec::new();
    let stage = ResourceStageTimer::start();
    let relevant_functions = collection_slot_summary_relevant_functions(module, types, dependency_graph);
    stage.log("resource_collection_slot_relevance");
    if !relevant_functions.iter().any(|&needed| needed) {
        return Ok((summaries, 0));
    }
    let stage = ResourceStageTimer::start();
    let mut inputs = vec![SlotInputs::default(); module.functions.len()];
    let mut worklist_relevant_functions = relevant_functions.clone();
    let mut preseeded_functions = vec![false; module.functions.len()];
    if let (Some(cache), Some(context)) = (
        summary_value_cache.as_deref_mut(),
        summary_value_cache_context,
    ) {
        preseed_collection_slot_lifecycle_summaries_from_value_cache(
            cache,
            context,
            types,
            module,
            &relevant_functions,
            dependency_graph.dependencies(),
            &mut worklist_relevant_functions,
            &mut preseeded_functions,
            &mut summaries,
            &mut inputs,
        );
    }
    stage.log("resource_collection_slot_preseed");
    #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
    if super::timing::compile_stage_timing_enabled() {
        // この時点で型引数を収集したのは、既存の保存候補を照合した関数だけである。
        std::eprintln!(
            "[compile-stage] resource_collection_slot_replay_probes={} restored={}",
            inputs.iter().filter(|input| input.type_params.is_some()).count(), summaries.len(),
        );
    }
    let stage = ResourceStageTimer::start();
    let mut worklist = SummaryWorklist::new_filtered_with_dependency_graph(
        module,
        worklist_relevant_functions,
        dependency_graph,
    );
    let mut summary_name_index = SummaryNameIndex::from_entries(&summaries);
    stage.log("resource_collection_slot_indices");
    let stage = ResourceStageTimer::start();
    #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
    if super::timing::compile_stage_timing_enabled() {
        super::collection_slot_summary_build_ops::take_leaf_visits();
    }
    while let Some(function_index) = worklist.pop_for(module, ResourceSummaryKind::CollectionSlot)? {
        let function = &module.functions[function_index];
        let function_start = ResourceFunctionTimer::start();
        let summary = {
            let collection_summary_index = summary_name_index.as_summary_index(&summaries);
            function_collection_slot_lifecycle_summary(
                function,
                types,
                raw_alias_summary_index,
                i32_scalar_summary_index,
                raw_init_summary_index,
                &collection_summary_index,
                &mut inputs[function_index],
            )
        };
        function_start.log("collection_slot_summary", function);
        if update_collection_slot_lifecycle_summary(
            &mut summaries,
            &mut summary_name_index,
            summary,
        ) {
            worklist.notify_changed(function_index);
        }
    }
    stage.log("resource_collection_slot_worklist");
    #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
    if super::timing::compile_stage_timing_enabled() {
        std::eprintln!(
            "[compile-stage] resource_collection_slot_summary_recomputations={} summaries={} functions={} type_parameter_walks={} leaf_ops={}",
            worklist.recomputations(), summaries.len(),
            inputs.iter().filter(|input| input.direct.is_some()).count(),
            inputs.iter().filter(|input| input.type_params.is_some()).count(),
            super::collection_slot_summary_build_ops::take_leaf_visits(),
        );
    }
    let stage = ResourceStageTimer::start();
    if let (Some(cache), Some(context)) = (
        summary_value_cache.as_deref_mut(),
        summary_value_cache_context,
    ) {
        let candidate_skipped_functions = worklist.unrecomputed_initial_skips(&preseeded_functions);
        record_resource_summary_value_cache_candidates(
            cache,
            context,
            types,
            module,
            dependency_graph.dependencies(),
            &candidate_skipped_functions,
            &summaries,
        );
    }
    stage.log("resource_collection_slot_value_store");
    let recomputations = worklist.recomputations();
    Ok((summaries, recomputations))
}

fn update_collection_slot_lifecycle_summary(
    summaries: &mut Vec<CollectionSlotLifecycleFunctionSummary>,
    summary_name_index: &mut SummaryNameIndex,
    summary: CollectionSlotLifecycleFunctionSummary,
) -> bool {
    let has_facts = collection_slot_lifecycle_summary_has_facts(&summary);
    let function = summary.function.clone();
    let position = summary_name_index.position(&function);
    match (has_facts, position) {
        (true, Some(index)) if summaries[index] == summary => false,
        (true, Some(index)) => {
            summaries[index] = summary;
            true
        }
        (true, None) => {
            summary_name_index.insert_at_end(&function, summaries.len());
            summaries.push(summary);
            true
        }
        (false, Some(index)) => {
            summaries.remove(index);
            summary_name_index.remove_and_shift(&function, index);
            true
        }
        (false, None) => false,
    }
}

fn function_collection_slot_lifecycle_summary(
    function: &ResourceFunction,
    types: &TypeCtx,
    raw_alias_summaries: &RawCellAddressReturnSummaryIndex<'_>,
    i32_scalar_summaries: &I32ScalarReturnSummaryIndex<'_>,
    raw_init_summaries: &RawCellInitializationFunctionSummaryIndex<'_>,
    collection_slot_summaries: &CollectionSlotLifecycleFunctionSummaryIndex<'_>,
    inputs: &mut SlotInputs,
) -> CollectionSlotLifecycleFunctionSummary {
    let (signature_carries_owner, body_directly_records_slot_lifecycle) =
        *inputs.direct.get_or_insert_with(|| {
            let owns = function_signature_carries_collection_slot_owner(types, function);
            (owns, !owns && function_body_directly_records_collection_slot_lifecycle(function))
        });
    if !signature_carries_owner
        && !body_directly_records_slot_lifecycle
        && !function_body_calls_collection_slot_summary(function, collection_slot_summaries)
    {
        return empty_collection_slot_lifecycle_summary(function);
    }
    let mut engine = ResourceCheckEngine {
        function: function.name.as_str(),
        types,
        raw_alias_summaries,
        i32_scalar_summaries,
        raw_init_summaries,
        collection_slot_summaries,
        transform_range_certificates: None,
        diagnostics: Vec::new(),
        auto_drop_points: Vec::new(),
        deferred: ResourceCheckDeferred::default(),
        path_alternatives: Default::default(),
    };
    let mut state = CollectionSlotSummaryBuildState::new(types, function);
    let mut ops = Vec::new();
    let mut return_transfers = Vec::new();
    let mut return_slots = Vec::new();
    let mut return_ranges = Vec::new();
    let mut return_paths = Vec::<CollectionSlotLifecycleReturnPath>::new();
    for block in &function.blocks {
        let block_entry_state = state.clone();
        collect_summary_ops_from_ops(
            &mut ops,
            &mut engine,
            &mut state,
            &function.params,
            collection_slot_summaries,
            &block.ops,
        );
        collect_return_facts_from_terminator(
            &mut return_transfers,
            &mut return_slots,
            &mut return_ranges,
            &mut return_paths,
            &state,
            &engine,
            &function.params,
            &block_entry_state,
            &block.ops,
            &block.terminator,
        );
    }
    // 再確保は Copy 要素の領域でも初期化済み範囲を移送する。呼び出し側から観測できるのは
    // 所有トークン自体の移送と、要素の状態を運ぶ値の移送である。長さや容量だけを返す
    // 関数に復帰経路を残すと、後続の呼び出しごとに同じ要素状態の組合せが増加する。
    if !signature_carries_owner
        && !body_directly_records_slot_lifecycle
        && ops.is_empty()
        && return_slots.is_empty()
        && return_ranges.is_empty()
        && return_paths.iter().all(|path| {
            path.ops.is_empty() && path.return_slots.is_empty() && path.return_ranges.is_empty()
        })
        && !return_transfers.iter().any(|transfer| {
            crate::resource_primitives::type_is_owner_token(types, transfer.source.ty)
                || type_can_carry_collection_slot_storage(types, transfer.source.ty)
        })
    {
        return empty_collection_slot_lifecycle_summary(function);
    }
    return_paths.retain(collection_return_path_carries_replay_facts);
    let mut summary = CollectionSlotLifecycleFunctionSummary {
        function: function.name.clone(),
        type_params: Vec::new(),
        ops,
        return_transfers,
        return_slots,
        return_ranges,
        return_paths,
    };
    // 空の要約は登録されない。型引数の境界は要約を公開するときにだけ構築する。
    if collection_slot_lifecycle_summary_has_facts(&summary) {
        summary.type_params = inputs.type_params(types, function);
    }
    summary
}

fn empty_collection_slot_lifecycle_summary(
    function: &ResourceFunction,
) -> CollectionSlotLifecycleFunctionSummary {
    CollectionSlotLifecycleFunctionSummary {
        function: function.name.clone(),
        type_params: Vec::new(),
        ops: Vec::new(),
        return_transfers: Vec::new(),
        return_slots: Vec::new(),
        return_ranges: Vec::new(),
        return_paths: Vec::new(),
    }
}

fn function_signature_carries_collection_slot_owner(
    types: &TypeCtx,
    function: &ResourceFunction,
) -> bool {
    function
        .params
        .iter()
        .any(|param| type_carries_collection_slot_owner(types, param.place.ty))
        || type_carries_collection_slot_owner(types, function.result)
}

fn function_body_directly_records_collection_slot_lifecycle(function: &ResourceFunction) -> bool {
    function
        .blocks
        .iter()
        .any(|block| block.ops.iter().any(op_records_collection_slot_lifecycle))
}

fn op_records_collection_slot_lifecycle(op: &ResourceOp) -> bool {
    match op {
        ResourceOp::CollectionSlotLifecycle { .. }
        | ResourceOp::CollectionStorageRelocate { .. }
        | ResourceOp::CollectionSlotDropTraversal { .. }
        | ResourceOp::CollectionSlotTransformRange { .. } => true,
        ResourceOp::Branch {
            then_ops, else_ops, ..
        } => {
            then_ops.iter().any(op_records_collection_slot_lifecycle)
                || else_ops.iter().any(op_records_collection_slot_lifecycle)
        }
        ResourceOp::Loop {
            condition_ops,
            body_ops,
            ..
        } => {
            condition_ops
                .iter()
                .any(op_records_collection_slot_lifecycle)
                || body_ops.iter().any(op_records_collection_slot_lifecycle)
        }
        ResourceOp::Match { arms, .. } => arms
            .iter()
            .any(|arm| arm.ops.iter().any(op_records_collection_slot_lifecycle)),
        _ => false,
    }
}

fn function_body_calls_collection_slot_summary(
    function: &ResourceFunction,
    collection_slot_summaries: &CollectionSlotLifecycleFunctionSummaryIndex<'_>,
) -> bool {
    function.blocks.iter().any(|block| {
        block
            .ops
            .iter()
            .any(|op| op_calls_collection_slot_summary(op, collection_slot_summaries))
    })
}

fn op_calls_collection_slot_summary(
    op: &ResourceOp,
    collection_slot_summaries: &CollectionSlotLifecycleFunctionSummaryIndex<'_>,
) -> bool {
    match op {
        ResourceOp::Call {
            target: ResourceCallTarget::User {
                name: callee_name, ..
            },
            ..
        } => collection_slot_summaries
            .get(callee_name)
            .is_some_and(collection_slot_lifecycle_summary_has_facts),
        ResourceOp::Branch {
            then_ops, else_ops, ..
        } => {
            then_ops
                .iter()
                .any(|op| op_calls_collection_slot_summary(op, collection_slot_summaries))
                || else_ops
                    .iter()
                    .any(|op| op_calls_collection_slot_summary(op, collection_slot_summaries))
        }
        ResourceOp::Loop {
            condition_ops,
            body_ops,
            ..
        } => {
            condition_ops
                .iter()
                .any(|op| op_calls_collection_slot_summary(op, collection_slot_summaries))
                || body_ops
                    .iter()
                    .any(|op| op_calls_collection_slot_summary(op, collection_slot_summaries))
        }
        ResourceOp::Match { arms, .. } => arms.iter().any(|arm| {
            arm.ops
                .iter()
                .any(|op| op_calls_collection_slot_summary(op, collection_slot_summaries))
        }),
        _ => false,
    }
}

fn collection_slot_lifecycle_summary_has_facts(
    summary: &CollectionSlotLifecycleFunctionSummary,
) -> bool {
    !summary.ops.is_empty()
        || !summary.return_transfers.is_empty()
        || !summary.return_slots.is_empty()
        || !summary.return_ranges.is_empty()
        || !summary.return_paths.is_empty()
}

fn collection_return_path_carries_replay_facts(path: &CollectionSlotLifecycleReturnPath) -> bool {
    !path.ops.is_empty()
        || !path.return_transfers.is_empty()
        || !path.return_slots.is_empty()
        || !path.return_ranges.is_empty()
        || path.return_variant.is_some()
}

#[cfg(test)]
#[path = "collection_slot_summary_build_tests.rs"]
mod tests;

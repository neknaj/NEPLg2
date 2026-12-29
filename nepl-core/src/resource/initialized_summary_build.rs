extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

use crate::types::TypeCtx;

use super::cell_state::CellTable;
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::collection_slot_summary_model::CollectionSlotLifecycleFunctionSummaryIndex;
use super::function_alias::FunctionAliasTable;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
#[cfg(test)]
use super::initialized_alias_flow::RawCellAddressReturnSummary;
use super::initialized_alias_flow::RawCellAddressReturnSummaryIndex;
#[cfg(test)]
use super::initialized_scalar_flow::I32ScalarReturnSummary;
use super::initialized_scalar_flow::I32ScalarReturnSummaryIndex;
use super::initialized_summary::{
    RawCellInitializationFunctionSummary, RawCellInitializationFunctionSummaryIndex, ReturnFlowFacts,
};
#[cfg(test)]
use super::initialized_summary_build_relevance::raw_cell_initialization_summary_relevance_with_graph;
use super::initialized_summary_build_relevance::{
    raw_cell_initialization_call_boundary_summary_relevance_with_graph, reference_target_type,
};
use super::initialized_summary_build_update::update_raw_cell_initialization_summary;
use super::initialized_summary_build_value_cache::{
    preseed_raw_cell_initialization_summaries_from_value_cache,
    record_raw_cell_initialization_summary_value_cache_candidates,
};
use super::initialized_summary_cells::collect_return_initialized_raw_cells;
use super::initialized_summary_param_byte_ranges::collect_param_initialized_raw_byte_ranges;
use super::initialized_summary_param_cells::collect_param_initialized_raw_cells;
use super::initialized_summary_read::ParamAccessRequirements;
use super::initialized_summary_slot_read::certified_slot_reads;
use super::initialized_summary_release_build::collect_param_access_requirements_from_ops;
use super::initialized_summary_return_byte_ranges::collect_return_initialized_raw_byte_ranges;
use super::initialized_summary_seed::seed_summary_input_place;
use super::initialized_summary_variant_build::{
    collect_variant_param_initialized_raw_cells_from_return, variant_return_origin,
};
use super::initialized_summary_variant_merge::VariantReturnFacts;
use super::initialized_summary_variant_type::return_type_may_have_variant_param_summary;
use super::initialized_variant::PendingVariantRawCellInitializations;
use super::model::{ResourceFunction, ResourceModule, ResourceTerminator};
use super::owner_summary_type_params::owner_summary_type_params;
use super::place_utils::reference_target_place;
use super::raw_realloc::PendingRawReallocs;
use super::report::ResourceCheckDeferred;
use super::resource_summary_value_cache::{
    ResourceSummaryValueCache, ResourceSummaryValueCacheContext,
};
use super::summary_dependency::ResourceSummaryDependencyGraph;
use super::summary_index::SummaryNameIndex;
use super::summary_limit::{ResourceSummaryKind, ResourceSummaryLimit};
use super::summary_worklist::SummaryWorklist;
use super::timing::ResourceFunctionTimer;
#[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
use super::timing::{resource_raw_init_summary_timing_enabled, resource_timing_function_matches};

#[cfg(test)]
pub(super) fn compute_raw_cell_initialization_function_summaries(
    module: &ResourceModule,
    types: &TypeCtx,
    raw_alias_summaries: &[RawCellAddressReturnSummary],
    i32_scalar_summaries: &[I32ScalarReturnSummary],
    summary_value_cache: Option<&mut ResourceSummaryValueCache>,
    summary_value_cache_context: Option<&ResourceSummaryValueCacheContext>,
) -> Vec<RawCellInitializationFunctionSummary> {
    let dependency_graph = ResourceSummaryDependencyGraph::build(module);
    compute_raw_cell_initialization_function_summaries_with_recomputations(
        module,
        types,
        raw_alias_summaries,
        i32_scalar_summaries,
        &dependency_graph,
        summary_value_cache,
        summary_value_cache_context,
    )
    .0
}

#[cfg(test)]
pub(super) fn compute_raw_cell_initialization_function_summaries_with_recomputations(
    module: &ResourceModule,
    types: &TypeCtx,
    raw_alias_summaries: &[RawCellAddressReturnSummary],
    i32_scalar_summaries: &[I32ScalarReturnSummary],
    dependency_graph: &ResourceSummaryDependencyGraph,
    summary_value_cache: Option<&mut ResourceSummaryValueCache>,
    summary_value_cache_context: Option<&ResourceSummaryValueCacheContext>,
) -> (Vec<RawCellInitializationFunctionSummary>, usize) {
    compute_raw_cell_initialization_function_summaries_with_recomputations_inner(
        module,
        types,
        &RawCellAddressReturnSummaryIndex::new(raw_alias_summaries),
        &I32ScalarReturnSummaryIndex::new(i32_scalar_summaries),
        &ReturnFlowFacts::new(module, types),
        dependency_graph,
        summary_value_cache,
        summary_value_cache_context,
        RawCellInitializationSummaryScope::DirectBuilder,
    )
    .unwrap()
}

pub(super) fn compute_call_boundary_raw_cell_initialization_function_summaries_with_recomputations(
    module: &ResourceModule,
    types: &TypeCtx,
    raw_alias_summary_index: &RawCellAddressReturnSummaryIndex<'_>,
    i32_scalar_summary_index: &I32ScalarReturnSummaryIndex<'_>,
    return_flow_facts: &ReturnFlowFacts<'_>,
    dependency_graph: &ResourceSummaryDependencyGraph,
    summary_value_cache: Option<&mut ResourceSummaryValueCache>,
    summary_value_cache_context: Option<&ResourceSummaryValueCacheContext>,
) -> Result<(Vec<RawCellInitializationFunctionSummary>, usize), ResourceSummaryLimit> {
    compute_raw_cell_initialization_function_summaries_with_recomputations_inner(
        module,
        types,
        raw_alias_summary_index,
        i32_scalar_summary_index,
        return_flow_facts,
        dependency_graph,
        summary_value_cache,
        summary_value_cache_context,
        RawCellInitializationSummaryScope::CallBoundary,
    )
}

#[derive(Clone, Copy)]
enum RawCellInitializationSummaryScope {
    #[cfg(test)]
    DirectBuilder,
    CallBoundary,
}

fn compute_raw_cell_initialization_function_summaries_with_recomputations_inner(
    module: &ResourceModule,
    types: &TypeCtx,
    raw_alias_summary_index: &RawCellAddressReturnSummaryIndex<'_>,
    i32_scalar_summary_index: &I32ScalarReturnSummaryIndex<'_>,
    return_flow_facts: &ReturnFlowFacts<'_>,
    dependency_graph: &ResourceSummaryDependencyGraph,
    mut summary_value_cache: Option<&mut ResourceSummaryValueCache>,
    summary_value_cache_context: Option<&ResourceSummaryValueCacheContext>,
    scope: RawCellInitializationSummaryScope,
) -> Result<(Vec<RawCellInitializationFunctionSummary>, usize), ResourceSummaryLimit> {
    let relevant = match scope {
        #[cfg(test)]
        RawCellInitializationSummaryScope::DirectBuilder => {
            raw_cell_initialization_summary_relevance_with_graph(
                module,
                types,
                raw_alias_summary_index,
                dependency_graph,
            )
        }
        RawCellInitializationSummaryScope::CallBoundary => {
            raw_cell_initialization_call_boundary_summary_relevance_with_graph(
                module,
                types,
                raw_alias_summary_index,
                dependency_graph,
            )
        }
    };
    let mut worklist_relevant_functions = relevant.clone();
    let mut preseeded_functions = vec![false; module.functions.len()];
    let mut summaries = Vec::new();
    let mut replay_plan = match (
        summary_value_cache.as_deref_mut(),
        summary_value_cache_context,
    ) {
        (Some(cache), Some(context))
            if cache.stable_entry_collection_enabled()
                || cache.has_raw_init_complete_leaf_replay_entries(context) =>
        {
            Some(cache.begin_raw_init_summary_replay_plan(
                context,
                types,
                module,
                dependency_graph,
                &relevant,
            ))
        }
        _ => None,
    };
    if let (Some(cache), Some(context)) = (
        summary_value_cache.as_deref_mut(),
        summary_value_cache_context,
    ) {
        if cache.has_raw_init_complete_leaf_replay_entries(context) {
            preseed_raw_cell_initialization_summaries_from_value_cache(
                cache,
                context,
                types,
                module,
                &relevant,
                dependency_graph.raw_init_dependencies(),
                &mut worklist_relevant_functions,
                &mut preseeded_functions,
                &mut summaries,
                replay_plan.as_mut(),
            );
        }
    }
    // 初期化検査に必要な領域の移送は、読み出しや格納を伴わない経路から先に求める。
    // 要素のライフサイクル全体は初期化要約の確定後に検査する。
    let relocations = super::collection_slot_summary_build::initial_relocations(
        module,
        types,
        raw_alias_summary_index,
        i32_scalar_summary_index,
        return_flow_facts,
        dependency_graph,
        &worklist_relevant_functions,
    );
    let collection_slot_summaries = CollectionSlotLifecycleFunctionSummaryIndex::new(&relocations);
    let mut worklist = SummaryWorklist::new_filtered_with_dependency_edges(
        module,
        worklist_relevant_functions,
        dependency_graph.raw_init_dependents(),
        dependency_graph.raw_init_initial_order(),
    );
    let mut summary_name_index = SummaryNameIndex::from_entries(&summaries);
    while let Some(function_index) =
        worklist.pop_for(module, ResourceSummaryKind::Initialization)?
    {
        let function = &module.functions[function_index];
        let function_start = ResourceFunctionTimer::start();
        let summary = {
            let raw_init_summary_index = RawCellInitializationFunctionSummaryIndex::with_flow_facts(
                summary_name_index.as_summary_index(&summaries),
                return_flow_facts,
            );
            function_raw_cell_initialization_summary(
                function,
                types,
                raw_alias_summary_index,
                i32_scalar_summary_index,
                &raw_init_summary_index,
                &collection_slot_summaries,
                &dependency_graph.recursive_targets(module, function_index),
                None,
            )
        };
        function_start.log("raw_init_summary", function);
        if update_raw_cell_initialization_summary(&mut summaries, &mut summary_name_index, summary)
        {
            worklist.notify_changed(function_index);
        }
    }
    if let (Some(cache), Some(context)) = (
        summary_value_cache.as_deref_mut(),
        summary_value_cache_context,
    ) {
        if cache.stable_entry_collection_enabled() {
            let candidate_skipped_functions =
                worklist.unrecomputed_initial_skips(&preseeded_functions);
            record_raw_cell_initialization_summary_value_cache_candidates(
                cache,
                context,
                types,
                module,
                dependency_graph.raw_init_dependencies(),
                &relevant,
                &candidate_skipped_functions,
                &summaries,
                replay_plan.as_mut(),
            );
        }
    }
    if let (Some(cache), Some(plan)) = (summary_value_cache.as_deref_mut(), replay_plan) {
        cache.finish_raw_init_summary_replay_plan(plan);
    }
    #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
    if std::env::var_os("NEPL_COMPILE_STAGE_TIMING").is_some() {
        std::eprintln!(
            "[compile-stage] resource_raw_init_summary_recomputations={} summaries={}",
            worklist.recomputations(),
            summaries.len()
        );
        std::eprintln!(
            "[compile-stage] resource_raw_init_summary_relevant_functions={}",
            relevant.iter().filter(|is_relevant| **is_relevant).count()
        );
        std::eprintln!(
            "[compile-stage] resource_raw_init_summary_dependency_edges={}",
            dependency_graph
                .raw_init_dependencies()
                .iter()
                .map(Vec::len)
                .sum::<usize>()
        );
    }
    let recomputations = worklist.recomputations();
    Ok((summaries, recomputations))
}

pub(super) fn function_raw_cell_initialization_summary(
    function: &ResourceFunction,
    types: &TypeCtx,
    raw_alias_summaries: &RawCellAddressReturnSummaryIndex<'_>,
    i32_scalar_summaries: &I32ScalarReturnSummaryIndex<'_>,
    raw_init_summaries: &RawCellInitializationFunctionSummaryIndex<'_>,
    collection_slot_summaries: &CollectionSlotLifecycleFunctionSummaryIndex<'_>,
    recursive_targets: &[&str],
    callback_bindings: Option<FunctionAliasTable>,
) -> RawCellInitializationFunctionSummary {
    let engine = ResourceCheckEngine {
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
    let mut cells = CellTable::default();
    let mut raw_aliases = RawCellAddressAliases::default();
    let mut collection_slots = CollectionSlotStateTable::new();
    let reads_only = callback_bindings.is_some();
    let mut function_aliases = callback_bindings.unwrap_or_default();
    let mut pending_reallocs = PendingRawReallocs::default();
    for param in &function.params {
        seed_summary_input_place(types, &mut cells, &mut raw_aliases, &param.place);
        if let Some(target_ty) = reference_target_type(types, param.place.ty) {
            let target = reference_target_place(&param.place, target_ty);
            seed_summary_input_place(types, &mut cells, &mut raw_aliases, &target);
        }
    }

    let mut out = RawCellInitializationFunctionSummary {
        function: function.name.clone(),
        type_params: owner_summary_type_params(types, function),
        return_cells: Vec::new(),
        return_byte_ranges: Vec::new(),
        param_cells: Vec::new(),
        param_byte_ranges: Vec::new(),
        param_release_requirements: Vec::new(),
        variant_param_cells: Vec::new(),
        variant_param_byte_ranges: Vec::new(),
        variant_required_param_cells: Vec::new(),
        variant_conditions: Vec::new(),
    };
    let mut guaranteed_return_cells = None;
    let mut guaranteed_return_byte_ranges = None;
    let mut guaranteed_param_cells = None;
    let mut guaranteed_param_byte_ranges = None;
    let mut variant_initializations = PendingVariantRawCellInitializations::default();
    let mut variant_facts = VariantReturnFacts::default();
    #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
    let raw_init_timing = RawInitSummaryTiming::from_env(function);
    for block in &function.blocks {
        let variant_origin = match &block.terminator {
            ResourceTerminator::Return { value: Some(value), .. }
                if return_type_may_have_variant_param_summary(types, value.ty) =>
            {
                variant_return_origin(&block.ops, value)
            }
            _ => None,
        };
        #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
        let release_start = raw_init_timing.start("release_requirements");
        let slot_reads = if variant_origin.is_none() && function.blocks.len() == 1 {
            certified_slot_reads(&engine, function, &block.ops)
        } else {
            Vec::new()
        };
        collect_param_access_requirements_from_ops(
            &mut ParamAccessRequirements {
                loop_candidates: None,
                slot_reads: &slot_reads,
                releases: &mut out.param_release_requirements,
                reads: &mut variant_facts.requirements,
                guarded_loads: variant_origin.is_some(),
                recursive_targets,
            },
            &engine,
            &mut cells,
            &mut collection_slots,
            &mut raw_aliases,
            &mut function_aliases,
            &mut pending_reallocs,
            &mut variant_initializations,
            &function.params,
            raw_init_summaries,
            &block.ops,
        );
        #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
        raw_init_timing.finish("release_requirements", release_start);
        if reads_only {
            continue;
        }
        if let ResourceTerminator::Return { value, .. } = &block.terminator {
            let mut path_return_cells = Vec::new();
            if let Some(value) = value {
                #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
                let return_cells_start = raw_init_timing.start("return_cells");
                collect_return_initialized_raw_cells(
                    &mut path_return_cells,
                    types,
                    &function.params,
                    &cells,
                    &raw_aliases,
                    value,
                );
                #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
                raw_init_timing.finish("return_cells", return_cells_start);
            }
            merge_guaranteed_facts(&mut guaranteed_return_cells, path_return_cells);

            let mut path_return_byte_ranges = Vec::new();
            if let Some(value) = value {
                #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
                let return_byte_ranges_start = raw_init_timing.start("return_byte_ranges");
                collect_return_initialized_raw_byte_ranges(
                    &mut path_return_byte_ranges,
                    types,
                    &function.params,
                    &cells,
                    &raw_aliases,
                    value,
                );
                #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
                raw_init_timing.finish("return_byte_ranges", return_byte_ranges_start);
            }
            merge_guaranteed_facts(&mut guaranteed_return_byte_ranges, path_return_byte_ranges);

            let mut path_param_cells = Vec::new();
            #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
            let param_cells_start = raw_init_timing.start("param_cells");
            collect_param_initialized_raw_cells(
                &mut path_param_cells,
                types,
                &cells,
                &raw_aliases,
                &function.params,
            );
            #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
            raw_init_timing.finish("param_cells", param_cells_start);
            merge_guaranteed_facts(&mut guaranteed_param_cells, path_param_cells);

            let mut path_param_byte_ranges = Vec::new();
            #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
            let param_byte_ranges_start = raw_init_timing.start("param_byte_ranges");
            collect_param_initialized_raw_byte_ranges(
                &mut path_param_byte_ranges,
                types,
                &cells,
                &raw_aliases,
                &function.params,
            );
            #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
            raw_init_timing.finish("param_byte_ranges", param_byte_ranges_start);
            merge_guaranteed_facts(&mut guaranteed_param_byte_ranges, path_param_byte_ranges);
        }
        if let ResourceTerminator::Return {
            value: Some(value), ..
        } = &block.terminator
        {
            if !return_type_may_have_variant_param_summary(types, value.ty) {
                continue;
            }
            // 直接構築した列挙値でも、引数を介した読み出しは呼び出し時の初期化を要する。
            if let Some(origin) = variant_origin {
                #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
                let variant_start = raw_init_timing.start("variant_param_cells");
                collect_variant_param_initialized_raw_cells_from_return(
                    &mut variant_facts,
                    &engine,
                    &function.params,
                    &block.ops,
                    value,
                    origin,
                );
                #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
                raw_init_timing.finish("variant_param_cells", variant_start);
            } else if !super::place_utils::place_is_never(types, value)
                && !variant_initializations.forward_return_writes(
                    &mut variant_facts, types, &cells, &raw_aliases,
                    function, value, recursive_targets,
                )
            {
                variant_facts.record_unknown_return();
            }
        }
    }
    if reads_only {
        // 関数値に応じて追加されるのは読み出しの必要条件だけである。
        // ある候補による書き込みを別の候補の初期化の根拠にしない。
        out.param_release_requirements.clear();
        if let Some(base) = raw_init_summaries.get(&function.name) {
            out = base.clone();
        }
        for read in variant_facts.requirements {
            if !out.variant_required_param_cells.contains(&read) {
                out.variant_required_param_cells.push(read);
            }
        }
        out.variant_required_param_cells.sort_unstable();
        return out;
    }
    out.return_byte_ranges = guaranteed_return_byte_ranges.unwrap_or_default();
    out.return_cells = guaranteed_return_cells.unwrap_or_default();
    variant_facts.finish(&mut out);
    if out.type_params.is_empty() && !out.return_byte_ranges.is_empty() {
        if let [block] = function.blocks.as_slice() {
            if let ResourceTerminator::Return { value: Some(value), .. } = &block.terminator {
                super::initialized_prefix_proof::record_count_bounds(
                    types, &cells, &raw_aliases, &variant_initializations, value,
                    &mut out.return_byte_ranges,
                );
            }
        }
    }
    // 相互再帰で同じ読み出し条件が異なる順に集まっても、要約の変更と見なさない。
    out.variant_required_param_cells.sort_unstable();
    out.param_cells = guaranteed_param_cells.unwrap_or_default();
    out.param_byte_ranges = guaranteed_param_byte_ranges.unwrap_or_default();
    // 親を初期化すると以前の子の状態が消えるため、短い射影から順に復元する。
    out.return_cells.sort_by_key(|cell| cell.suffix.len());
    out.param_cells.sort_by_key(|cell| cell.suffix.len());
    out.variant_param_cells
        .sort_by_key(|cell| cell.suffix.len());
    out
}

fn merge_guaranteed_facts<T: Clone + Eq>(guaranteed: &mut Option<Vec<T>>, path: Vec<T>) {
    match guaranteed {
        Some(existing) => {
            existing.retain(|fact| path.contains(fact));
        }
        None => {
            *guaranteed = Some(path);
        }
    }
}

#[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
struct RawInitSummaryTiming<'a> {
    function_name: &'a str,
    enabled: bool,
}

#[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
impl<'a> RawInitSummaryTiming<'a> {
    fn from_env(function: &'a ResourceFunction) -> Self {
        let enabled = resource_raw_init_summary_timing_enabled()
            && resource_timing_function_matches(&function.name);
        Self {
            function_name: function.name.as_str(),
            enabled,
        }
    }

    fn start(&self, stage: &'static str) -> Option<std::time::Instant> {
        if !self.enabled {
            return None;
        }
        std::eprintln!(
            "[resource-raw-init-summary-timing] start function={} stage={}",
            self.function_name,
            stage
        );
        Some(std::time::Instant::now())
    }

    fn finish(&self, stage: &'static str, start: Option<std::time::Instant>) {
        if let Some(start) = start {
            std::eprintln!(
                "[resource-raw-init-summary-timing] end function={} stage={} elapsed_ms={}",
                self.function_name,
                stage,
                start.elapsed().as_millis()
            );
        }
    }
}

#[cfg(test)]
#[path = "initialized_summary_build_tests.rs"]
mod tests;

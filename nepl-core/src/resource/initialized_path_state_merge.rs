extern crate alloc;

use alloc::vec::Vec;
use core::borrow::Borrow;

use super::cell_state::CellTable;
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::function_alias::FunctionAliasTable;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_path_state::ResourceCheckState;
use super::initialized_variant::PendingVariantRawCellInitializations;
use super::raw_realloc::PendingRawReallocs;

pub(super) fn merge_resource_check_states(
    alternatives: &[impl Borrow<ResourceCheckState>],
) -> ResourceCheckState {
    // 到達可能な腕ごとに経路を選択するときも、各経路の検査表を複製せずに合流する。
    let n = alternatives.len();
    let mut cell_paths = Vec::with_capacity(n);
    let mut collection_slot_paths = Vec::with_capacity(n);
    let mut alias_paths = Vec::with_capacity(n);
    let mut function_alias_paths = Vec::with_capacity(n);
    let mut pending_realloc_paths = Vec::with_capacity(n);
    let mut variant_initialization_paths = Vec::with_capacity(n);
    for item in alternatives {
        let state: &ResourceCheckState = item.borrow();
        cell_paths.push(&state.cells);
        collection_slot_paths.push(&state.collection_slots);
        alias_paths.push(&state.raw_aliases);
        function_alias_paths.push(&state.function_aliases);
        pending_realloc_paths.push(&state.pending_reallocs);
        variant_initialization_paths.push(&state.variant_initializations);
    }
    let merged_raw_aliases = RawCellAddressAliases::merge_initialized_path_refs(&alias_paths);
    ResourceCheckState {
        cells: CellTable::merge_path_refs_with_raw_aliases(
            &cell_paths,
            &alias_paths,
            &merged_raw_aliases,
        ),
        collection_slots: CollectionSlotStateTable::merge_paths_with_offsets(
            &collection_slot_paths,
            &alias_paths,
        ),
        raw_aliases: merged_raw_aliases,
        function_aliases: FunctionAliasTable::merge_path_refs(&function_alias_paths),
        pending_reallocs: PendingRawReallocs::merge_path_refs(&pending_realloc_paths),
        variant_initializations: PendingVariantRawCellInitializations::merge_path_refs(
            &variant_initialization_paths,
        ),
    }
}

pub(super) fn dedup_resource_check_states(states: &mut Vec<ResourceCheckState>) {
    let mut unique: Vec<ResourceCheckState> = Vec::new();
    for state in states.drain(..) {
        if let Some(existing) = unique.iter_mut().find(|existing| **existing == state) {
            existing.cells.retain_common_read_causes(&state.cells);
        } else {
            unique.push(state);
        }
    }
    *states = unique;
}

pub(super) fn merge_path_alternatives_into(
    alternatives: &[ResourceCheckState],
    cells: &mut CellTable,
    collection_slots: &mut CollectionSlotStateTable,
    raw_aliases: &mut RawCellAddressAliases,
    function_aliases: &mut FunctionAliasTable,
    pending_reallocs: &mut PendingRawReallocs,
    variant_initializations: &mut PendingVariantRawCellInitializations,
) {
    if alternatives.is_empty() {
        return;
    }
    let merged = merge_resource_check_states(alternatives);
    *cells = merged.cells;
    *collection_slots = merged.collection_slots;
    *raw_aliases = merged.raw_aliases;
    *function_aliases = merged.function_aliases;
    *pending_reallocs = merged.pending_reallocs;
    *variant_initializations = merged.variant_initializations;
}

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

use super::cell_state::CellTable;
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::function_alias::FunctionAliasTable;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
pub(super) use super::initialized_path_state_merge::merge_path_alternatives_into;
use super::initialized_path_state_merge::{
    dedup_resource_check_states, merge_resource_check_states,
};
use super::initialized_summary_engine::summary_check_engine;
use super::model::{CellState, Place, ResourceOp};
use super::report::ResourceCheckDiagnostic;
use super::raw_realloc::PendingRawReallocs;
use super::{
    drop_point_path::ResourceDropPointPath,
    initialized_variant::PendingVariantRawCellInitializations,
};
use crate::types::{TypeCtx, TypeKind};

const MAX_PATH_SENSITIVE_ALTERNATIVES: usize = 4;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct ResourceCheckState {
    pub(super) cells: CellTable,
    pub(super) collection_slots: CollectionSlotStateTable,
    pub(super) raw_aliases: RawCellAddressAliases,
    pub(super) function_aliases: FunctionAliasTable,
    pub(super) pending_reallocs: PendingRawReallocs,
    pub(super) variant_initializations: PendingVariantRawCellInitializations,
}

impl ResourceCheckState {
    pub(super) fn new(
        cells: CellTable,
        collection_slots: CollectionSlotStateTable,
        raw_aliases: RawCellAddressAliases,
        function_aliases: FunctionAliasTable,
        pending_reallocs: PendingRawReallocs,
        variant_initializations: PendingVariantRawCellInitializations,
    ) -> Self {
        Self {
            cells,
            collection_slots,
            raw_aliases,
            function_aliases,
            pending_reallocs,
            variant_initializations,
        }
    }
}

#[derive(Clone, Default)]
pub(super) enum ResourcePathAlternatives {
    #[default]
    None,
    Feasible(Vec<ResourceCheckState>),
}

pub(super) fn path_states_need_replay(states: &[ResourceCheckState]) -> bool {
    let Some(first) = states.first() else {
        return false;
    };
    // 分岐の結果と初期化範囲の対応は、状態を統合すると失われることがある。
    // 状態が異なる経路では、要素の移動と解放を経路ごとに検査する。
    states.iter().skip(1).any(|state| {
        state.cells != first.cells
            || state.collection_slots != first.collection_slots
            || state.raw_aliases != first.raw_aliases
            || state.function_aliases != first.function_aliases
            || state.pending_reallocs != first.pending_reallocs
            || state.variant_initializations != first.variant_initializations
    })
}

#[cfg(test)]
pub(super) fn control_path_states_need_replay(
    types: &TypeCtx,
    states: &[ResourceCheckState],
    output: &Place,
) -> bool {
    control_path_states_need_replay_with_merged(types, states, output, None)
}

/// control output の path replay が必要かを、必要なら既存の merged state で判定する。
///
/// branch / match の caller は後続の直線 state へ path alternatives を必ず merge するため、
/// replay 判定が copy/unit output の maybe-moved 確認を行うと、同じ alternatives を二度
/// merge してしまう。merged_state が渡された場合はその結果を再利用し、渡されない
/// helper/test 経路では従来通り必要になった時点で merge する。
pub(super) fn control_path_states_need_replay_with_merged(
    types: &TypeCtx,
    states: &[ResourceCheckState],
    output: &Place,
    merged_state: Option<&ResourceCheckState>,
) -> bool {
    if !path_states_need_replay(states) {
        return false;
    }
    if states_have_resource_replay_relevant_difference(states) {
        return true;
    }
    if !place_type_is_unit(types, output) && !types.is_copy(output.ty) {
        return true;
    }
    let Some(merged_state) = merged_state else {
        return merge_resource_check_states(states)
            .cells
            .has_maybe_moved_non_copy_entries(types);
    };
    merged_state.cells.has_maybe_moved_non_copy_entries(types)
}

/// loop exit/body paths の replay が必要かを、必要なら既存の merged state で判定する。
///
/// loop は branch / match と違って value output を持たないため、copy / unit output の
/// 追加判定は不要である。collection slot、function alias、pending realloc、
/// variant payload のような resource proof payload に差分が残る場合は path ごとの
/// 後続検査が必要である。一方で scalar facts や local copy cell の差分だけなら、
/// merged state の conservative lattice で後続検査へ渡せるため、path alternatives を
/// 残して後続 operation を重複実行する必要はない。
pub(super) fn loop_path_states_need_replay_with_merged(
    types: &TypeCtx,
    states: &[ResourceCheckState],
    merged_state: Option<&ResourceCheckState>,
) -> bool {
    if !path_states_need_replay(states) {
        return false;
    }
    if loop_states_have_resource_replay_relevant_difference(states) {
        return true;
    }
    let Some(merged_state) = merged_state else {
        return merge_resource_check_states(states)
            .cells
            .has_maybe_moved_non_copy_entries(types);
    };
    merged_state.cells.has_maybe_moved_non_copy_entries(types)
}

fn states_have_resource_replay_relevant_difference(states: &[ResourceCheckState]) -> bool {
    let Some(first) = states.first() else {
        return false;
    };
    states.iter().skip(1).any(|state| {
        state.collection_slots != first.collection_slots
            || !state
                .raw_aliases
                .raw_address_identity_equal(&first.raw_aliases)
            || state.function_aliases != first.function_aliases
            || state.pending_reallocs != first.pending_reallocs
            || !state
                .variant_initializations
                .resource_payload_entries_equal(&first.variant_initializations)
    })
}

fn loop_states_have_resource_replay_relevant_difference(states: &[ResourceCheckState]) -> bool {
    let Some(first) = states.first() else {
        return false;
    };
    states.iter().skip(1).any(|state| {
        state.collection_slots != first.collection_slots
            || !state
                .raw_aliases
                .raw_address_groups_equal(&first.raw_aliases)
            || state.function_aliases != first.function_aliases
            || state.pending_reallocs != first.pending_reallocs
            || !state
                .variant_initializations
                .resource_payload_entries_equal(&first.variant_initializations)
    })
}

fn place_type_is_unit(types: &TypeCtx, place: &Place) -> bool {
    let resolved = types.resolve_named_type_id(types.resolve_id(place.ty));
    resolved == types.unit() || matches!(types.get_ref(resolved), TypeKind::Unit)
}

#[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
pub(super) fn log_path_state_replay_reason(
    function: &str,
    label: &str,
    states: &[ResourceCheckState],
) {
    let Some(filter) = std::env::var("NEPL_RESOURCE_PATH_REPLAY_DEBUG_FUNCTION")
        .ok()
        .filter(|filter| function.contains(filter))
    else {
        return;
    };
    let _ = filter;
    let Some(first) = states.first() else {
        return;
    };
    for (index, state) in states.iter().enumerate().skip(1) {
        std::eprintln!(
            "[resource-path-replay] function={} label={} path={} cells={} collection_slots={} raw_aliases={} function_aliases={} pending_reallocs={} variant_initializations={}",
            function,
            label,
            index,
            state.cells != first.cells,
            state.collection_slots != first.collection_slots,
            state.raw_aliases != first.raw_aliases,
            state.function_aliases != first.function_aliases,
            state.pending_reallocs != first.pending_reallocs,
            state.variant_initializations != first.variant_initializations,
        );
    }
}

#[cfg(any(target_os = "none", target_arch = "wasm32"))]
pub(super) fn log_path_state_replay_reason(
    _function: &str,
    _label: &str,
    _states: &[ResourceCheckState],
) {
}

/// 同じ領域の n 個の添字を昇順に並べたとき、先頭の k 個が初期化済みで
/// 残りが破棄済みなら、初期化範囲は n + 1 通りである。領域を持たない経路は
/// 別に扱う。複数の領域や互いに異なる添字の集合を含む場合は全経路を合流させる。
fn initialized_prefix_groups(states: &[ResourceCheckState]) -> Option<Vec<usize>> {
    use super::collection_slot_lifecycle::CollectionSlotState;
    use super::model::{PlaceProjection, ResourceOffset};
    use alloc::collections::{BTreeMap, BTreeSet};

    let mut storage = None;
    let mut offsets = BTreeSet::new();
    let mut groups = BTreeMap::new();
    let mut indices = Vec::with_capacity(states.len());
    for state in states {
        let entries = state.collection_slots.entries();
        let mut last_live = None;
        let mut first_dropped = None;
        let mut live = 0usize;
        for entry in entries {
            let [prefix @ .., PlaceProjection::StorageOffset(ResourceOffset::Known(offset)), PlaceProjection::Deref] =
                entry.slot.projections.as_slice()
            else {
                return None;
            };
            let owner = (&entry.slot.root, prefix, entry.slot.ty, entries.len());
            if *storage.get_or_insert(owner) != owner {
                return None;
            }
            offsets.insert(*offset);
            match entry.state {
                CollectionSlotState::Initialized(_) => {
                    live += 1;
                    last_live = Some(last_live.map_or(*offset, |i: usize| i.max(*offset)));
                }
                CollectionSlotState::Dropped(_) => {
                    first_dropped = Some(first_dropped.map_or(*offset, |i: usize| i.min(*offset)));
                }
                _ => return None,
            }
        }
        if matches!((last_live, first_dropped), (Some(i), Some(j)) if i >= j) {
            return None;
        }
        let group_count = groups.len();
        let key = (!entries.is_empty()).then_some(live);
        indices.push(*groups.entry(key).or_insert(group_count));
    }
    let (_, _, _, count) = storage?;
    (offsets.len() == count && groups.len() > 1).then_some(indices)
}

/// 同じ列挙子を返す経路でも、直前に末尾を削除したかどうかで追加先が異なる。
/// 定数と記号のどちらで添字を表す場合も、初期化済みの要素と列挙子が一致する
/// 経路を同一の群とし、経路数の上限内で各群の要素数と所有者の対応を保つ。
fn live_slot_groups(
    states: &[ResourceCheckState],
    result: Option<&Place>,
) -> Option<Vec<usize>> {
    use super::model::{PlaceProjection, ResourceOffset};
    // 列挙子がないときは、定数添字の連続区間と領域の有無を
    // initialized_prefix_groups が区別する。先に生存要素だけで合流させない。
    let include_known = result.is_some_and(|result| {
        states.iter().any(|state| state.variant_initializations.concrete_variant(result).is_some())
    });
    if !states.iter().any(|state| {
        state.collection_slots.entries().iter().any(|entry| {
            entry.slot.projections.iter().any(|p| match p {
                PlaceProjection::StorageOffset(ResourceOffset::Known(_)) => include_known,
                PlaceProjection::StorageOffset(
                    ResourceOffset::Symbolic { .. }
                    | ResourceOffset::ScaledSymbolic { .. }
                    | ResourceOffset::Offset { .. }
                    | ResourceOffset::ScaledOffset { .. },
                ) => true,
                _ => false,
            })
        })
    }) {
        return None;
    }
    fn live_slots(
        state: &ResourceCheckState,
    ) -> impl Iterator<Item = &super::collection_slot_state_table::CollectionSlotStateEntry> {
        use super::collection_slot_lifecycle::CollectionSlotState;
        state.collection_slots.entries().iter().filter(|entry| {
            matches!(entry.state, CollectionSlotState::Initialized(_))
        })
    }
    let mut representatives: Vec<&ResourceCheckState> = Vec::new();
    let mut indices = Vec::with_capacity(states.len());
    for state in states {
        let group = representatives.iter().position(|first| {
            live_slots(first).eq(live_slots(state))
                && result.is_none_or(|result| {
                    first.variant_initializations.concrete_variant(result)
                        == state.variant_initializations.concrete_variant(result)
                })
        });
        match group {
            Some(index) => indices.push(index),
            None if representatives.len() < MAX_PATH_SENSITIVE_ALTERNATIVES => {
                indices.push(representatives.len());
                representatives.push(state);
            }
            None => return None,
        }
    }
    (representatives.len() > 1).then_some(indices)
}

fn merge_by_initialized_prefix(states: Vec<ResourceCheckState>) -> Vec<ResourceCheckState> {
    let Some(indices) = initialized_prefix_groups(&states)
        .or_else(|| live_slot_groups(&states, None))
    else {
        return vec![merge_resource_check_states(&states)];
    };
    merge_slot_groups(states, indices)
}

fn merge_slot_groups(
    states: Vec<ResourceCheckState>,
    indices: Vec<usize>,
) -> Vec<ResourceCheckState> {
    let mut groups: Vec<Vec<ResourceCheckState>> = Vec::new();
    for (index, state) in indices.into_iter().zip(states) {
        if index == groups.len() {
            groups.push(Vec::new());
        }
        groups[index].push(state);
    }
    groups.into_iter().map(merge_prefix_group).collect()
}

/// 同じ長さが、ある経路では定数、他の経路では差分で記録される。
/// すべての経路で値が確定し、一致したフィールドだけを合流後にも残す。
fn merge_prefix_group(mut group: Vec<ResourceCheckState>) -> ResourceCheckState {
    use super::model::PlaceProjection;
    if group.len() == 1 {
        return group.remove(0);
    }
    let mut merged = merge_resource_check_states(&group);
    let Some(item) = group[0].collection_slots.entries().first() else {
        return merged;
    };
    for place in group[0].raw_aliases.i32_value_condition_candidate_places() {
        if place.root != item.slot.root
            || !place.projections.iter().all(|p| {
                matches!(
                    p,
                    PlaceProjection::Field { .. } | PlaceProjection::EnumPayload { .. }
                )
            })
            || merged.raw_aliases.i32_value(&place).is_some()
        {
            continue;
        }
        let Some(value) = group[0].raw_aliases.i32_value(&place) else {
            continue;
        };
        if group[1..]
            .iter()
            .all(|p| p.raw_aliases.i32_value(&place) == Some(value))
        {
            merged.raw_aliases.set_i32_value(&place, value);
        }
    }
    merged
}

impl ResourcePathAlternatives {
    pub(super) fn from_states(mut states: Vec<ResourceCheckState>) -> Self {
        if states.len() > MAX_PATH_SENSITIVE_ALTERNATIVES {
            dedup_resource_check_states(&mut states);
        }
        // 空集合はすべての経路が到達不能であることを表す。
        // 経路を分ける必要がない場合は None に保つ。
        if states.len() > MAX_PATH_SENSITIVE_ALTERNATIVES {
            states = merge_by_initialized_prefix(states);
        }
        Self::Feasible(states)
    }

    pub(super) fn from_states_preserving_result_variants(
        states: Vec<ResourceCheckState>,
        result: &super::model::Place,
    ) -> Self {
        if states.len() <= MAX_PATH_SENSITIVE_ALTERNATIVES {
            return Self::from_states(states);
        }
        if let Some(indices) = live_slot_groups(&states, Some(result)) {
            return Self::Feasible(merge_slot_groups(states, indices));
        }
        let mut groups: Vec<(Option<alloc::string::String>, Vec<ResourceCheckState>)> = Vec::new();
        for state in states {
            let variant = state
                .variant_initializations
                .concrete_variant(result)
                .map(alloc::string::String::from);
            if let Some((_, grouped)) = groups
                .iter_mut()
                .find(|(existing_variant, _)| existing_variant == &variant)
            {
                grouped.push(state);
            } else {
                groups.push((variant, vec![state]));
            }
        }
        if groups
            .iter()
            .all(|(variant, _)| variant.as_deref().is_none())
        {
            let states = groups
                .into_iter()
                .flat_map(|(_, grouped)| grouped)
                .collect::<Vec<_>>();
            return Self::from_states(states);
        }

        let mut states = Vec::new();
        for (variant, mut group) in groups {
            if group.len() > MAX_PATH_SENSITIVE_ALTERNATIVES {
                dedup_resource_check_states(&mut group);
            }
            let mut collapsed = if group.len() > MAX_PATH_SENSITIVE_ALTERNATIVES {
                merge_resource_check_states(&group)
            } else if group.len() == 1 {
                group.remove(0)
            } else {
                merge_resource_check_states(&group)
            };
            if let Some(variant) = variant {
                collapsed
                    .variant_initializations
                    .record_concrete_variant(result, &variant);
            }
            states.push(collapsed);
        }
        Self::Feasible(states)
    }

    pub(super) fn into_feasible_states(self) -> Option<Vec<ResourceCheckState>> {
        match self {
            ResourcePathAlternatives::None => None,
            ResourcePathAlternatives::Feasible(states) => Some(states),
        }
    }

    #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
    pub(super) fn len(&self) -> usize {
        match self {
            ResourcePathAlternatives::None => 0,
            ResourcePathAlternatives::Feasible(states) => states.len(),
        }
    }
}

impl ResourceCheckEngine<'_> {
    pub(super) fn advance_path_alternatives_after_op(
        &mut self,
        entry_cells: &CellTable,
        alternatives: Vec<ResourceCheckState>,
        op: &ResourceOp,
        path: ResourceDropPointPath,
    ) -> Vec<ResourceCheckState> {
        let mut out = Vec::new();
        for mut state in alternatives {
            let mut path_engine = summary_check_engine(self);
            path_engine.check_op(
                &mut state.cells,
                &mut state.collection_slots,
                &mut state.raw_aliases,
                &mut state.function_aliases,
                &mut state.pending_reallocs,
                &mut state.variant_initializations,
                op,
                path.clone(),
            );
            match core::mem::take(&mut path_engine.path_alternatives).into_feasible_states() {
                Some(path_alternatives) => out.extend(path_alternatives),
                None => out.push(state),
            }
            // 失敗した経路だけでは、全経路で値が移動済みかを判定できない。
            // この操作が直接参照する値には、操作前の合流点での状態を用いる。
            for diagnostic in &mut path_engine.diagnostics {
                let ResourceCheckDiagnostic::CellUnavailable { place, state, .. } = diagnostic else {
                    continue;
                };
                let operand = match op {
                    ResourceOp::Read { source, .. }
                    | ResourceOp::Borrow { source, .. }
                    | ResourceOp::Move { source, .. } => source,
                    _ => continue,
                };
                if *state == CellState::Moved
                    && place == operand
                    && entry_cells.availability_state_with_types(self.types, place)
                        == CellState::MaybeMoved
                {
                    *state = CellState::MaybeMoved;
                }
            }
            self.absorb_path_engine_output(path_engine);
        }
        // 先行する分岐ごとに検査した場合、各状態では一つの列挙子しか返さない
        // ことがある。全経路を合流する直前にも、実際に所有領域を持つすべての
        // 経路で同じ初期化範囲が成立することを通常の分岐と同じ規則で確かめる。
        if let ResourceOp::Branch { output, .. } | ResourceOp::Match { output, .. } = op {
            super::initialized_prefix_proof::preserve_returned_ranges(self.types, output, &mut out);
        }
        out
    }

    fn absorb_path_engine_output(&mut self, path_engine: ResourceCheckEngine<'_>) {
        for diagnostic in path_engine.diagnostics {
            if !self.diagnostics.contains(&diagnostic) {
                self.diagnostics.push(diagnostic);
            }
        }
        for drop_point in path_engine.auto_drop_points {
            if !self.auto_drop_points.contains(&drop_point) {
                self.auto_drop_points.push(drop_point);
            }
        }
        self.deferred.branch_merges += path_engine.deferred.branch_merges;
        self.deferred.loop_merges += path_engine.deferred.loop_merges;
        self.deferred.match_merges += path_engine.deferred.match_merges;
    }
}

#[cfg(test)]
#[path = "initialized_path_state_tests.rs"]
mod tests;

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

impl ResourcePathAlternatives {
    pub(super) fn from_states(mut states: Vec<ResourceCheckState>) -> Self {
        if states.len() > MAX_PATH_SENSITIVE_ALTERNATIVES {
            dedup_resource_check_states(&mut states);
        }
        // 空集合はすべての経路が到達不能であることを表す。
        // 経路を分ける必要がない場合は None に保つ。
        if states.len() > MAX_PATH_SENSITIVE_ALTERNATIVES {
            // 経路数が上限を超えた場合は、全経路で保証できる初期化状態を使う。
            states = vec![merge_resource_check_states(&states)];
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

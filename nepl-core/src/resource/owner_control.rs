use alloc::vec::Vec;

use crate::span::Span;
use crate::types::TypeKind;

use super::condition_fact::record_condition_fact_value_constraints;
use super::function_alias::FunctionAliasTable;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{
    OwnerState, Place, ResourceConditionFact, ResourceMatchArm, ResourceMatchPattern, ResourceOp,
};
use super::owner_check::ResourceOwnerCheckEngine;
use super::owner_match_payload::{remaining_enum_patterns, retire_inactive_enum_payload_owners};
use super::owner_raw_view::RawAddressViewTable;
use super::owner_state::OwnerTable;
use super::owner_variant::PendingVariantOwnerEffects;
use super::place_utils::match_bind_payload_place;
use super::raw_realloc::{
    raw_realloc_condition_outcome, PendingRawReallocs, RawReallocConditionOutcome,
};
use super::report::ResourceOwnerOperation;
use super::storage_origin::StorageOriginTable;
use super::variant_name::match_pattern_variant_name;

#[derive(Clone, Default)]
pub(super) struct OwnerMatchPathState {
    pub(super) owners: OwnerTable,
    pub(super) function_aliases: FunctionAliasTable,
    pub(super) raw_aliases: RawCellAddressAliases,
    pub(super) raw_views: RawAddressViewTable,
    pub(super) storage_origins: StorageOriginTable,
    pub(super) pending_reallocs: PendingRawReallocs,
    pub(super) variant_owner_effects: PendingVariantOwnerEffects,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OwnerMatchOracleSnapshot {
    owners: (Vec<super::model::OwnerStateEntry>, usize),
    function_aliases: FunctionAliasTable,
    raw_aliases: RawCellAddressAliases,
    raw_views: Vec<(Place, super::owner_raw_view_model::RawAddressViewOwnership)>,
    storage_origins: (Vec<super::model::StorageOriginEntry>, Vec<(Place, Place)>),
    pending_reallocs: PendingRawReallocs,
    variant_owner_effects: PendingVariantOwnerEffects,
}

#[cfg(test)]
impl OwnerMatchOracleSnapshot {
    pub(super) fn storage_origin(&self, place: &Place) -> Option<super::model::StorageOrigin> {
        self.storage_origins
            .0
            .iter()
            .find(|entry| &entry.place == place)
            .map(|entry| entry.origin)
    }
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OwnerMatchEngineOracleSnapshot {
    diagnostics: Vec<super::report::ResourceOwnerDiagnostic>,
    deferred: super::report::ResourceOwnerCheckDeferred,
    owner_extent_requirements: Vec<super::owner_extent::PendingOwnerExtentRequirement>,
    memory_span_requirements: Vec<super::summary::OwnerMemorySpanRequirement>,
}

#[cfg(test)]
impl OwnerMatchEngineOracleSnapshot {
    pub(super) fn diagnostic_count(&self) -> usize {
        self.diagnostics.len()
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct OwnerMatchEngineEffectCheckpoint {
    diagnostics_len: usize,
    deferred: super::report::ResourceOwnerCheckDeferred,
    owner_extent_requirements_len: usize,
    memory_span_requirements_len: usize,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OwnerMatchEngineEffectDelta {
    diagnostics: Vec<super::report::ResourceOwnerDiagnostic>,
    deferred: super::report::ResourceOwnerCheckDeferred,
    owner_extent_requirements: Vec<super::owner_extent::PendingOwnerExtentRequirement>,
    memory_span_requirements: Vec<super::summary::OwnerMemorySpanRequirement>,
}

#[allow(dead_code)]
#[derive(Debug)]
pub(super) struct OwnerMatchEngineEffectAccumulator {
    ordered: Vec<OwnerMatchEngineEffectDelta>,
    complete: bool,
}

impl Default for OwnerMatchEngineEffectAccumulator {
    fn default() -> Self {
        Self {
            ordered: Vec::new(),
            complete: true,
        }
    }
}

#[allow(dead_code)]
impl OwnerMatchEngineEffectAccumulator {
    pub(super) fn push(&mut self, delta: OwnerMatchEngineEffectDelta) {
        self.ordered.push(delta);
    }

    pub(super) fn extend(&mut self, child: Self) {
        self.complete &= child.complete;
        self.ordered.extend(child.ordered);
    }

    pub(super) fn mark_incomplete(&mut self) {
        self.complete = false;
    }

    pub(super) fn is_complete(&self) -> bool {
        self.complete
    }

    pub(super) fn delta_count(&self) -> usize {
        self.ordered.len()
    }

    pub(super) fn absorb_into(self, engine: &mut ResourceOwnerCheckEngine<'_>) {
        assert!(
            self.complete,
            "incomplete match engine effects must not become oracle authority"
        );
        for delta in self.ordered {
            engine.absorb_match_engine_effect_delta(delta);
        }
    }

    pub(super) fn absorb_into_and_retain(
        self,
        engine: &mut ResourceOwnerCheckEngine<'_>,
    ) -> Self {
        assert!(
            self.complete,
            "incomplete match engine effects must not become traversal authority"
        );
        for delta in &self.ordered {
            engine.absorb_match_engine_effect_delta(delta.clone());
        }
        self
    }
}

impl OwnerMatchPathState {
    /// 合流先で全ての表を再構築できるとき、親の表を一つの経路に移す。
    fn take_parent(
        owners: &mut OwnerTable,
        function_aliases: &mut FunctionAliasTable,
        raw_aliases: &mut RawCellAddressAliases,
        raw_views: &mut RawAddressViewTable,
        storage_origins: &mut StorageOriginTable,
        pending_reallocs: &mut PendingRawReallocs,
        variant_owner_effects: &mut PendingVariantOwnerEffects,
    ) -> Self {
        Self {
            owners: core::mem::take(owners),
            function_aliases: core::mem::take(function_aliases),
            raw_aliases: core::mem::take(raw_aliases),
            raw_views: core::mem::take(raw_views),
            storage_origins: core::mem::take(storage_origins),
            pending_reallocs: core::mem::take(pending_reallocs),
            variant_owner_effects: core::mem::take(variant_owner_effects),
        }
    }

    pub(super) fn from_parent(
        owners: &OwnerTable,
        function_aliases: &FunctionAliasTable,
        raw_aliases: &RawCellAddressAliases,
        raw_views: &RawAddressViewTable,
        storage_origins: &StorageOriginTable,
        pending_reallocs: &PendingRawReallocs,
        variant_owner_effects: &PendingVariantOwnerEffects,
    ) -> Self {
        Self {
            owners: owners.clone(),
            function_aliases: function_aliases.clone(),
            raw_aliases: raw_aliases.clone(),
            raw_views: raw_views.clone(),
            storage_origins: storage_origins.clone(),
            pending_reallocs: pending_reallocs.clone(),
            variant_owner_effects: variant_owner_effects.clone(),
        }
    }

    #[cfg(test)]
    pub(super) fn oracle_snapshot(&self) -> OwnerMatchOracleSnapshot {
        OwnerMatchOracleSnapshot {
            owners: self.owners.oracle_snapshot(),
            function_aliases: self.function_aliases.clone(),
            raw_aliases: self.raw_aliases.clone(),
            raw_views: self.raw_views.oracle_snapshot(),
            storage_origins: self.storage_origins.oracle_snapshot(),
            pending_reallocs: self.pending_reallocs.clone(),
            variant_owner_effects: self.variant_owner_effects.clone(),
        }
    }
}

#[derive(Default)]
pub(super) struct OwnerMatchPathStates<'a> {
    output: Option<&'a Place>,
    owner_paths: Vec<OwnerTable>,
    function_alias_paths: Vec<FunctionAliasTable>,
    raw_alias_paths: Vec<RawCellAddressAliases>,
    raw_view_paths: Vec<RawAddressViewTable>,
    storage_origin_paths: Vec<StorageOriginTable>,
    pending_realloc_paths: Vec<PendingRawReallocs>,
    variant_owner_effect_paths: Vec<PendingVariantOwnerEffects>,
}

impl<'a> OwnerMatchPathStates<'a> {
    pub(super) fn for_output(output: &'a Place) -> Self {
        Self {
            output: Some(output),
            ..Self::default()
        }
    }

    pub(super) fn push(&mut self, path: OwnerMatchPathState) {
        self.owner_paths.push(path.owners);
        self.function_alias_paths.push(path.function_aliases);
        self.raw_alias_paths.push(path.raw_aliases);
        self.raw_view_paths.push(path.raw_views);
        self.storage_origin_paths.push(path.storage_origins);
        self.pending_realloc_paths.push(path.pending_reallocs);
        self.variant_owner_effect_paths
            .push(path.variant_owner_effects);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn merge_match_path_states(
    engine: &mut ResourceOwnerCheckEngine<'_>,
    span: Span,
    owners: &mut OwnerTable,
    function_aliases: &mut FunctionAliasTable,
    raw_aliases: &mut RawCellAddressAliases,
    raw_views: &mut RawAddressViewTable,
    storage_origins: &mut StorageOriginTable,
    pending_reallocs: &mut PendingRawReallocs,
    variant_owner_effects: &mut PendingVariantOwnerEffects,
    mut paths: OwnerMatchPathStates<'_>,
) -> bool {
    if paths.owner_paths.is_empty() {
        return false;
    }
    // 経路ごとに移動元の異なる所有者は、合流前に現在の格納場所へ移す。
    for result in PendingVariantOwnerEffects::divergent_results(
        &paths.variant_owner_effect_paths,
        paths.output,
    ) {
        for (i, effects) in paths.variant_owner_effect_paths.iter_mut().enumerate() {
            if effects.has_result_effects(&result) {
                effects.materialize_result_owner_effects(
                    engine,
                    &mut paths.owner_paths[i],
                    &mut paths.raw_alias_paths[i],
                    &mut paths.raw_view_paths[i],
                    &mut paths.storage_origin_paths[i],
                    &result,
                    span,
                );
            }
        }
    }
    let merged_raw_aliases = RawCellAddressAliases::merge_paths(&paths.raw_alias_paths);
    *owners = OwnerTable::merge_paths_with_raw_aliases(&paths.owner_paths, &merged_raw_aliases);
    *function_aliases = FunctionAliasTable::merge_paths(&paths.function_alias_paths);
    *raw_aliases = merged_raw_aliases;
    *raw_views = RawAddressViewTable::merge_paths(&paths.raw_view_paths);
    *storage_origins = StorageOriginTable::merge_paths(&paths.storage_origin_paths);
    *pending_reallocs = PendingRawReallocs::merge_paths(&paths.pending_realloc_paths);
    *variant_owner_effects =
        PendingVariantOwnerEffects::merge_paths(&paths.variant_owner_effect_paths);
    true
}

impl ResourceOwnerCheckEngine<'_> {
    #[cfg(test)]
    pub(super) fn match_oracle_snapshot(&self) -> OwnerMatchEngineOracleSnapshot {
        OwnerMatchEngineOracleSnapshot {
            diagnostics: self.diagnostics.clone(),
            deferred: self.deferred,
            owner_extent_requirements: self.owner_extent_requirements.clone(),
            memory_span_requirements: self.memory_span_requirements.clone(),
        }
    }

    #[allow(dead_code)]
    pub(super) fn match_engine_effect_checkpoint(&self) -> OwnerMatchEngineEffectCheckpoint {
        OwnerMatchEngineEffectCheckpoint {
            diagnostics_len: self.diagnostics.len(),
            deferred: self.deferred,
            owner_extent_requirements_len: self.owner_extent_requirements.len(),
            memory_span_requirements_len: self.memory_span_requirements.len(),
        }
    }

    #[allow(dead_code)]
    pub(super) fn match_engine_effect_delta(
        &self,
        checkpoint: OwnerMatchEngineEffectCheckpoint,
    ) -> OwnerMatchEngineEffectDelta {
        assert!(
            self.diagnostics.len() >= checkpoint.diagnostics_len,
            "match diagnostics must not precede their checkpoint"
        );
        assert!(
            self.owner_extent_requirements.len() >= checkpoint.owner_extent_requirements_len,
            "match owner extent requirements must not precede their checkpoint"
        );
        assert!(
            self.memory_span_requirements.len() >= checkpoint.memory_span_requirements_len,
            "match memory span requirements must not precede their checkpoint"
        );
        OwnerMatchEngineEffectDelta {
            diagnostics: self.diagnostics[checkpoint.diagnostics_len..].to_vec(),
            deferred: super::report::ResourceOwnerCheckDeferred {
                branch_merges: self
                    .deferred
                    .branch_merges
                    .checked_sub(checkpoint.deferred.branch_merges)
                    .expect("branch merge count must not precede its checkpoint"),
                loop_merges: self
                    .deferred
                    .loop_merges
                    .checked_sub(checkpoint.deferred.loop_merges)
                    .expect("loop merge count must not precede its checkpoint"),
                match_merges: self
                    .deferred
                    .match_merges
                    .checked_sub(checkpoint.deferred.match_merges)
                    .expect("match merge count must not precede its checkpoint"),
            },
            owner_extent_requirements: self.owner_extent_requirements
                [checkpoint.owner_extent_requirements_len..]
                .to_vec(),
            memory_span_requirements: self.memory_span_requirements
                [checkpoint.memory_span_requirements_len..]
                .to_vec(),
        }
    }

    #[allow(dead_code)]
    pub(super) fn absorb_match_engine_effect_delta(
        &mut self,
        delta: OwnerMatchEngineEffectDelta,
    ) {
        self.diagnostics.extend(delta.diagnostics);
        self.deferred.branch_merges += delta.deferred.branch_merges;
        self.deferred.loop_merges += delta.deferred.loop_merges;
        self.deferred.match_merges += delta.deferred.match_merges;
        self.owner_extent_requirements
            .extend(delta.owner_extent_requirements);
        for requirement in delta.memory_span_requirements {
            if !self.memory_span_requirements.contains(&requirement) {
                self.memory_span_requirements.push(requirement);
            }
        }
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_generic_match_oracle(
        mut self,
        mut state: OwnerMatchPathState,
        output: &Place,
        scrutinee: &Place,
        arms: &[ResourceMatchArm],
        span: Span,
        post_ops: &[ResourceOp],
    ) -> (OwnerMatchOracleSnapshot, OwnerMatchEngineOracleSnapshot) {
        self.check_match(
            &mut state.owners,
            &mut state.function_aliases,
            &mut state.raw_aliases,
            &mut state.raw_views,
            &mut state.storage_origins,
            &mut state.pending_reallocs,
            &mut state.variant_owner_effects,
            output,
            scrutinee,
            false,
            arms,
            span,
        );
        self.check_ops(
            &mut state.owners,
            &mut state.function_aliases,
            &mut state.raw_aliases,
            &mut state.raw_views,
            &mut state.storage_origins,
            &mut state.pending_reallocs,
            &mut state.variant_owner_effects,
            post_ops,
        );
        (state.oracle_snapshot(), self.match_oracle_snapshot())
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_specialized_match_shadow_oracle(
        mut self,
        mut state: OwnerMatchPathState,
        output: &Place,
        scrutinee: &Place,
        arms: &[ResourceMatchArm],
        span: Span,
        post_ops: &[ResourceOp],
    ) -> (OwnerMatchOracleSnapshot, OwnerMatchEngineOracleSnapshot) {
        let mut arm_paths = OwnerMatchPathStates::for_output(output);
        for arm in arms {
            let Some(mut arm_state) = self.prepare_match_arm_path(
                &state.owners,
                &state.function_aliases,
                &state.raw_aliases,
                &state.raw_views,
                &state.storage_origins,
                &state.pending_reallocs,
                &state.variant_owner_effects,
                scrutinee,
                arm,
                Some(arms),
                span,
            ) else {
                continue;
            };
            self.check_ops(
                &mut arm_state.owners,
                &mut arm_state.function_aliases,
                &mut arm_state.raw_aliases,
                &mut arm_state.raw_views,
                &mut arm_state.storage_origins,
                &mut arm_state.pending_reallocs,
                &mut arm_state.variant_owner_effects,
                &arm.ops,
            );
            if self.finalize_match_arm_value(&mut arm_state, output, &arm.value, span) {
                arm_paths.push(arm_state);
            }
        }
        merge_match_path_states(
            &mut self,
            span,
            &mut state.owners,
            &mut state.function_aliases,
            &mut state.raw_aliases,
            &mut state.raw_views,
            &mut state.storage_origins,
            &mut state.pending_reallocs,
            &mut state.variant_owner_effects,
            arm_paths,
        );
        self.check_ops(
            &mut state.owners,
            &mut state.function_aliases,
            &mut state.raw_aliases,
            &mut state.raw_views,
            &mut state.storage_origins,
            &mut state.pending_reallocs,
            &mut state.variant_owner_effects,
            post_ops,
        );
        (state.oracle_snapshot(), self.match_oracle_snapshot())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_match_arm_path(
        &mut self,
        owners: &OwnerTable,
        function_aliases: &FunctionAliasTable,
        raw_aliases: &RawCellAddressAliases,
        raw_views: &RawAddressViewTable,
        storage_origins: &StorageOriginTable,
        pending_reallocs: &PendingRawReallocs,
        variant_owner_effects: &PendingVariantOwnerEffects,
        scrutinee: &Place,
        arm: &ResourceMatchArm,
        owned_arms: Option<&[ResourceMatchArm]>,
        span: Span,
    ) -> Option<OwnerMatchPathState> {
        let remaining = owned_arms
            .filter(|_| matches!(arm.pattern, ResourceMatchPattern::Wildcard))
            .filter(|_| {
                variant_owner_effects.has_result_effects(scrutinee)
                    || self.has_transferable_owner(owners, raw_aliases, scrutinee)
            })
            .and_then(|arms| remaining_enum_patterns(self.types, scrutinee, arms));
        let mut prepare = |pattern: &ResourceMatchPattern| {
            self.prepare_match_arm_pattern(
                owners,
                function_aliases,
                raw_aliases,
                raw_views,
                storage_origins,
                pending_reallocs,
                variant_owner_effects,
                scrutinee,
                arm,
                pattern,
                span,
            )
        };
        let Some(patterns) = remaining else {
            return prepare(&arm.pattern);
        };

        // Materialize payloads before joining. The wildcard body is common to
        // all remaining variants and must be checked only once.
        let mut states = patterns.filter_map(|pattern| prepare(&pattern));
        let first = states.next()?;
        let Some(second) = states.next() else {
            return Some(first);
        };
        let mut paths = OwnerMatchPathStates::default();
        paths.push(first);
        paths.push(second);
        for state in states {
            paths.push(state);
        }
        let mut merged = OwnerMatchPathState::default();
        merge_match_path_states(
            self,
            span,
            &mut merged.owners,
            &mut merged.function_aliases,
            &mut merged.raw_aliases,
            &mut merged.raw_views,
            &mut merged.storage_origins,
            &mut merged.pending_reallocs,
            &mut merged.variant_owner_effects,
            paths,
        );
        Some(merged)
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_match_arm_pattern(
        &mut self,
        owners: &OwnerTable,
        function_aliases: &FunctionAliasTable,
        raw_aliases: &RawCellAddressAliases,
        raw_views: &RawAddressViewTable,
        storage_origins: &StorageOriginTable,
        pending_reallocs: &PendingRawReallocs,
        variant_owner_effects: &PendingVariantOwnerEffects,
        scrutinee: &Place,
        arm: &ResourceMatchArm,
        pattern: &ResourceMatchPattern,
        span: Span,
    ) -> Option<OwnerMatchPathState> {
        if !variant_owner_effects.match_arm_reachable(scrutinee, pattern) {
            return None;
        }
        let mut state = OwnerMatchPathState::from_parent(
            owners,
            function_aliases,
            raw_aliases,
            raw_views,
            storage_origins,
            pending_reallocs,
            variant_owner_effects,
        );
        if let Some(selected_variant) = match_pattern_variant_name(pattern) {
            retire_inactive_enum_payload_owners(
                &mut state.owners,
                &mut state.raw_aliases,
                &mut state.raw_views,
                &mut state.storage_origins,
                scrutinee,
                &selected_variant,
            );
        }
        state.variant_owner_effects.apply_match_arm_returns(
            self,
            &mut state.owners,
            &mut state.raw_aliases,
            &mut state.raw_views,
            &mut state.storage_origins,
            scrutinee,
            pattern,
            span,
        );
        state
            .variant_owner_effects
            .apply_match_arm_value_conditions(&mut state.raw_aliases, scrutinee, pattern);
        if let Some(bind_local) = &arm.bind_local {
            if let Some(source) = match_bind_payload_place(scrutinee, arm, bind_local) {
                if !state.variant_owner_effects.reject_reserved_source_use(
                    self,
                    &state.owners,
                    &state.raw_aliases,
                    &source,
                    ResourceOwnerOperation::MatchValue,
                    span,
                ) {
                    state
                        .raw_aliases
                        .copy_scalar_facts_if_tracked(&source, bind_local);
                    self.transfer_owner(
                        &mut state.owners,
                        &mut state.raw_aliases,
                        &state.raw_views,
                        &mut state.storage_origins,
                        &source,
                        bind_local,
                        ResourceOwnerOperation::MatchValue,
                        span,
                    );
                }
                state.function_aliases.copy_alias(&source, bind_local);
                state.raw_views.copy(&source, bind_local);
                state.pending_reallocs.copy_result(&source, bind_local);
                state.variant_owner_effects.copy_result(&source, bind_local);
                state
                    .variant_owner_effects
                    .apply_match_arm_payload_conditions(
                        &mut state.raw_aliases,
                        scrutinee,
                        pattern,
                        Some(bind_local),
                    );
            } else {
                state.raw_aliases.clear(bind_local);
                state.raw_views.clear(bind_local);
                state.storage_origins.clear(bind_local);
                state.pending_reallocs.clear_result(bind_local);
                state.variant_owner_effects.clear_result(bind_local);
            }
        } else {
            state
                .variant_owner_effects
                .apply_match_arm_payload_conditions(
                    &mut state.raw_aliases,
                    scrutinee,
                    pattern,
                    None,
                );
        }
        state.variant_owner_effects.apply_match_arm(
            self,
            &mut state.owners,
            &mut state.raw_aliases,
            &mut state.raw_views,
            &mut state.storage_origins,
            scrutinee,
            pattern,
            span,
        );
        Some(state)
    }

    pub(super) fn finalize_match_arm_value(
        &mut self,
        state: &mut OwnerMatchPathState,
        output: &Place,
        value: &Place,
        span: Span,
    ) -> bool {
        self.finalize_path_value(state, output, value, ResourceOwnerOperation::MatchValue, span)
    }

    pub(super) fn check_branch(
        &mut self,
        owners: &mut OwnerTable,
        function_aliases: &mut FunctionAliasTable,
        raw_aliases: &mut RawCellAddressAliases,
        raw_views: &mut RawAddressViewTable,
        storage_origins: &mut StorageOriginTable,
        pending_reallocs: &mut PendingRawReallocs,
        variant_owner_effects: &mut PendingVariantOwnerEffects,
        output: &Place,
        condition_fact: Option<&ResourceConditionFact>,
        then_ops: &[ResourceOp],
        then_value: &Place,
        else_ops: &[ResourceOp],
        else_value: &Place,
        span: Span,
    ) {
        let mut then_state = OwnerMatchPathState::from_parent(
            owners,
            function_aliases,
            raw_aliases,
            raw_views,
            storage_origins,
            pending_reallocs,
            variant_owner_effects,
        );
        // 両枝とも合流しない場合は親の状態を保存し、各枝の診断だけを記録する。
        let mut else_state = if self.place_is_never(then_value) && self.place_is_never(else_value) {
            then_state.clone()
        } else {
            OwnerMatchPathState::take_parent(
                owners,
                function_aliases,
                raw_aliases,
                raw_views,
                storage_origins,
                pending_reallocs,
                variant_owner_effects,
            )
        };
        self.refine_path(&mut then_state, condition_fact, true, span);
        self.refine_path(&mut else_state, condition_fact, false, span);
        self.check_path_ops(&mut then_state, then_ops);
        self.check_path_ops(&mut else_state, else_ops);

        let mut paths = OwnerMatchPathStates::for_output(output);
        if self.finalize_branch_path(&mut then_state, output, then_value, span) {
            paths.push(then_state);
        }
        if self.finalize_branch_path(&mut else_state, output, else_value, span) {
            paths.push(else_state);
        }
        merge_match_path_states(
            self,
            span,
            owners,
            function_aliases,
            raw_aliases,
            raw_views,
            storage_origins,
            pending_reallocs,
            variant_owner_effects,
            paths,
        );
    }

    pub(super) fn finalize_branch_path(
        &mut self,
        state: &mut OwnerMatchPathState,
        output: &Place,
        value: &Place,
        span: Span,
    ) -> bool {
        self.finalize_path_value(state, output, value, ResourceOwnerOperation::BranchValue, span)
    }

    fn finalize_path_value(
        &mut self,
        state: &mut OwnerMatchPathState,
        output: &Place,
        value: &Place,
        operation: ResourceOwnerOperation,
        span: Span,
    ) -> bool {
        if self.place_is_never(value) {
            return false;
        }
        if !state.variant_owner_effects.has_result_effects(value) {
            state.variant_owner_effects.materialize_result_owner_effects(
                self,
                &mut state.owners,
                &mut state.raw_aliases,
                &mut state.raw_views,
                &mut state.storage_origins,
                value,
                span,
            );
        }
        if !state.variant_owner_effects.reject_reserved_source_use(
            self,
            &state.owners,
            &state.raw_aliases,
            value,
            operation,
            span,
        ) {
            state.raw_aliases.copy_scalar_facts_if_tracked(value, output);
            self.transfer_owner(
                &mut state.owners,
                &mut state.raw_aliases,
                &state.raw_views,
                &mut state.storage_origins,
                value,
                output,
                operation,
                span,
            );
            state.raw_views.copy_non_owning(value, output);
            state.pending_reallocs.copy_result(value, output);
            state.variant_owner_effects.move_result(value, output);
            if state
                .variant_owner_effects
                .result_effects_have_temporary_sources(&state.raw_aliases, output)
            {
                state.variant_owner_effects.materialize_result_owner_effects(
                    self,
                    &mut state.owners,
                    &mut state.raw_aliases,
                    &mut state.raw_views,
                    &mut state.storage_origins,
                    output,
                    span,
                );
            }
        }
        true
    }

    fn refine_path(
        &mut self,
        state: &mut OwnerMatchPathState,
        fact: Option<&ResourceConditionFact>,
        truth: bool,
        span: Span,
    ) {
        self.apply_branch_condition_fact(
            &mut state.owners,
            &mut state.raw_aliases,
            &state.raw_views,
            &mut state.storage_origins,
            &mut state.pending_reallocs,
            fact,
            truth,
            span,
        );
    }

    fn check_path_ops(&mut self, state: &mut OwnerMatchPathState, ops: &[ResourceOp]) {
        self.check_ops(
            &mut state.owners,
            &mut state.function_aliases,
            &mut state.raw_aliases,
            &mut state.raw_views,
            &mut state.storage_origins,
            &mut state.pending_reallocs,
            &mut state.variant_owner_effects,
            ops,
        );
    }

    pub(super) fn check_loop(
        &mut self,
        owners: &mut OwnerTable,
        function_aliases: &mut FunctionAliasTable,
        raw_aliases: &mut RawCellAddressAliases,
        raw_views: &mut RawAddressViewTable,
        storage_origins: &mut StorageOriginTable,
        pending_reallocs: &mut PendingRawReallocs,
        variant_owner_effects: &mut PendingVariantOwnerEffects,
        condition_ops: &[ResourceOp],
        condition_fact: Option<&ResourceConditionFact>,
        body_ops: &[ResourceOp],
        span: Span,
    ) {
        let mut body = OwnerMatchPathState::take_parent(
            owners,
            function_aliases,
            raw_aliases,
            raw_views,
            storage_origins,
            pending_reallocs,
            variant_owner_effects,
        );
        // ループ内で更新する値には、二回目以降の条件評価で初期値を仮定できない。
        // 条件から導く範囲制約は、この後に各経路で改めて記録する。
        for ops in [condition_ops, body_ops] {
            super::model::visit_ops(ops, &mut |op| match op {
                ResourceOp::Assign { target, .. }
                | ResourceOp::Borrow {
                    source: target,
                    kind: super::model::BorrowKind::Unique,
                    ..
                } => body.raw_aliases.clear_scalar_facts(target),
                _ => {}
            });
        }
        self.check_path_ops(&mut body, condition_ops);
        let mut exit = body.clone();
        self.refine_path(&mut exit, condition_fact, false, span);
        self.refine_path(&mut body, condition_fact, true, span);
        self.check_path_ops(&mut body, body_ops);

        let mut paths = OwnerMatchPathStates::default();
        paths.push(exit);
        paths.push(body);
        merge_match_path_states(
            self,
            span,
            owners,
            function_aliases,
            raw_aliases,
            raw_views,
            storage_origins,
            pending_reallocs,
            variant_owner_effects,
            paths,
        );
    }

    pub(super) fn check_match(
        &mut self,
        owners: &mut OwnerTable,
        function_aliases: &mut FunctionAliasTable,
        raw_aliases: &mut RawCellAddressAliases,
        raw_views: &mut RawAddressViewTable,
        storage_origins: &mut StorageOriginTable,
        pending_reallocs: &mut PendingRawReallocs,
        variant_owner_effects: &mut PendingVariantOwnerEffects,
        output: &Place,
        scrutinee: &Place,
        scrutinee_is_borrow_target: bool,
        arms: &[ResourceMatchArm],
        span: Span,
    ) {
        let mut arm_paths = OwnerMatchPathStates::for_output(output);

        for arm in arms {
            let Some(mut arm_state) = self.prepare_match_arm_path(
                owners,
                function_aliases,
                raw_aliases,
                raw_views,
                storage_origins,
                pending_reallocs,
                variant_owner_effects,
                scrutinee,
                arm,
                (!scrutinee_is_borrow_target).then_some(arms),
                span,
            ) else {
                continue;
            };
            self.check_ops(
                &mut arm_state.owners,
                &mut arm_state.function_aliases,
                &mut arm_state.raw_aliases,
                &mut arm_state.raw_views,
                &mut arm_state.storage_origins,
                &mut arm_state.pending_reallocs,
                &mut arm_state.variant_owner_effects,
                &arm.ops,
            );
            if self.finalize_match_arm_value(&mut arm_state, output, &arm.value, span) {
                arm_paths.push(arm_state);
            }
        }
        merge_match_path_states(
            self,
            span,
            owners,
            function_aliases,
            raw_aliases,
            raw_views,
            storage_origins,
            pending_reallocs,
            variant_owner_effects,
            arm_paths,
        );
    }

    pub(super) fn apply_branch_condition_fact(
        &mut self,
        owners: &mut OwnerTable,
        raw_aliases: &mut RawCellAddressAliases,
        raw_views: &RawAddressViewTable,
        storage_origins: &mut StorageOriginTable,
        pending_reallocs: &mut PendingRawReallocs,
        fact: Option<&ResourceConditionFact>,
        truthy_path: bool,
        span: Span,
    ) {
        let Some(fact) = fact else {
            return;
        };
        record_condition_fact_value_constraints(raw_aliases, fact, truthy_path);
        if let Some((place, outcome)) = raw_realloc_condition_outcome(fact, truthy_path) {
            match outcome {
                RawReallocConditionOutcome::Success => {
                    if let Some(pending) = pending_reallocs.take_for_result(place) {
                        self.transfer_owner(
                            owners,
                            raw_aliases,
                            raw_views,
                            storage_origins,
                            &pending.storage_source,
                            &pending.result,
                            ResourceOwnerOperation::ReallocInput,
                            span,
                        );
                        owners.set_live_extent(&pending.result, pending.new_extent);
                        return;
                    }
                }
                RawReallocConditionOutcome::Failure => {
                    if pending_reallocs.take_for_result(place).is_some() {
                        self.discard_non_owned_raw_address_owner(
                            owners,
                            raw_aliases,
                            storage_origins,
                            place,
                        );
                        return;
                    }
                }
            }
        }
        match fact {
            ResourceConditionFact::EqZero { place } if truthy_path => {
                self.discard_non_owned_raw_address_owner(
                    owners,
                    raw_aliases,
                    storage_origins,
                    place,
                );
            }
            ResourceConditionFact::NeZero { place } if !truthy_path => {
                self.discard_non_owned_raw_address_owner(
                    owners,
                    raw_aliases,
                    storage_origins,
                    place,
                );
            }
            ResourceConditionFact::Positive { place } if !truthy_path => {
                self.discard_non_owned_raw_address_owner(
                    owners,
                    raw_aliases,
                    storage_origins,
                    place,
                );
            }
            ResourceConditionFact::NonPositive { place } if truthy_path => {
                self.discard_non_owned_raw_address_owner(
                    owners,
                    raw_aliases,
                    storage_origins,
                    place,
                );
            }
            ResourceConditionFact::Negative { place } if truthy_path => {
                self.discard_non_owned_raw_address_owner(
                    owners,
                    raw_aliases,
                    storage_origins,
                    place,
                );
            }
            ResourceConditionFact::NonNegative { place } if !truthy_path => {
                self.discard_non_owned_raw_address_owner(
                    owners,
                    raw_aliases,
                    storage_origins,
                    place,
                );
            }
            ResourceConditionFact::EqZero { .. }
            | ResourceConditionFact::NeZero { .. }
            | ResourceConditionFact::Positive { .. }
            | ResourceConditionFact::NonPositive { .. }
            | ResourceConditionFact::Negative { .. }
            | ResourceConditionFact::NonNegative { .. }
            | ResourceConditionFact::I32Relation { .. }
            | ResourceConditionFact::Constant(_)
            | ResourceConditionFact::Unknown
            | ResourceConditionFact::Any(_)
            | ResourceConditionFact::All(_) => {}
        }
    }

    fn discard_non_owned_raw_address_owner(
        &mut self,
        owners: &mut OwnerTable,
        raw_aliases: &mut RawCellAddressAliases,
        storage_origins: &mut StorageOriginTable,
        place: &Place,
    ) {
        if owners.state(place).is_none() && owners.descendant_entries(place).is_empty() {
            return;
        }
        let resolved_place =
            super::owner_alias::resolve_owner_alias_place(owners, raw_aliases, place);
        let descendants = owners.descendant_entries(&resolved_place);
        owners.set_state(&resolved_place, OwnerState::NoFreeObligation);
        storage_origins.clear(&resolved_place);
        raw_aliases.clear(place);
        raw_aliases.clear(&resolved_place);
        for entry in descendants {
            owners.set_state(&entry.place, OwnerState::NoFreeObligation);
            storage_origins.clear(&entry.place);
            raw_aliases.clear(&entry.place);
        }
    }

    fn place_is_never(&self, place: &Place) -> bool {
        matches!(
            self.types.get_ref(self.types.resolve_id(place.ty)),
            TypeKind::Never
        )
    }
}

#[cfg(test)]
#[path = "owner_control_split_tests.rs"]
mod split_tests;

#[cfg(test)]
mod tests {
    use alloc::string::ToString;
    use alloc::vec;
    use alloc::vec::Vec;

    use super::*;
    use crate::types::{TypeCtx, TypeId};

    fn clone_match_state(state: &OwnerMatchPathState) -> OwnerMatchPathState {
        OwnerMatchPathState::from_parent(
            &state.owners,
            &state.function_aliases,
            &state.raw_aliases,
            &state.raw_views,
            &state.storage_origins,
            &state.pending_reallocs,
            &state.variant_owner_effects,
        )
    }

    pub(super) fn empty_match_state() -> OwnerMatchPathState {
        OwnerMatchPathState {
            owners: OwnerTable::default(),
            function_aliases: FunctionAliasTable::default(),
            raw_aliases: RawCellAddressAliases::default(),
            raw_views: RawAddressViewTable::default(),
            storage_origins: StorageOriginTable::default(),
            pending_reallocs: PendingRawReallocs::default(),
            variant_owner_effects: PendingVariantOwnerEffects::default(),
        }
    }

    #[test]
    fn empty_match_path_merge_preserves_parent_state() {
        let mut owners = OwnerTable::default();
        let mut function_aliases = FunctionAliasTable::default();
        let mut raw_aliases = RawCellAddressAliases::default();
        let mut raw_views = RawAddressViewTable::default();
        let mut storage_origins = StorageOriginTable::default();
        let mut pending_reallocs = PendingRawReallocs::default();
        let mut variant_owner_effects = PendingVariantOwnerEffects::default();

        let types = TypeCtx::new();
        let summaries = Vec::new();
        let summary_index = super::super::summary::OwnerReturnSummaryIndex::new(&summaries);
        let mut engine = ResourceOwnerCheckEngine {
            function: "oracle",
            types: &types,
            summaries: &summary_index,
            diagnostics: Vec::new(),
            deferred: super::super::report::ResourceOwnerCheckDeferred::default(),
            owner_extent_requirements: Vec::new(),
            memory_span_requirements: Vec::new(),
            params: &[],
            owner_leaf_projection_cache: Default::default(),
        };
        assert!(!merge_match_path_states(
            &mut engine,
            Span::empty(crate::span::FileId(0), 0),
            &mut owners,
            &mut function_aliases,
            &mut raw_aliases,
            &mut raw_views,
            &mut storage_origins,
            &mut pending_reallocs,
            &mut variant_owner_effects,
            OwnerMatchPathStates::default(),
        ));
    }

    #[test]
    fn match_oracle_snapshot_observes_owner_allocation_identity() {
        let base = empty_match_state();
        let mut allocated = OwnerMatchPathState::from_parent(
            &base.owners,
            &base.function_aliases,
            &base.raw_aliases,
            &base.raw_views,
            &base.storage_origins,
            &base.pending_reallocs,
            &base.variant_owner_effects,
        );
        allocated
            .owners
            .allocate(&Place::local("owner".to_string(), TypeId(0)));

        let base_snapshot = base.oracle_snapshot();
        assert_eq!(base_snapshot, base.oracle_snapshot());
        assert_ne!(base_snapshot, allocated.oracle_snapshot());

        let owner = Place::local("owner".to_string(), TypeId(0));
        let other = Place::local("other".to_string(), TypeId(0));

        let mut changed = clone_match_state(&base);
        changed.function_aliases.set_alias(
            &owner,
            crate::function_identity::FunctionValueIdentity::new(
                "f".to_string(),
                None,
                TypeId(0),
                crate::ast::Effect::Pure,
                Vec::new(),
            ),
            super::super::model::ResourceFunctionValueKind::Plain,
        );
        assert_ne!(base_snapshot, changed.oracle_snapshot());

        let mut changed = clone_match_state(&base);
        changed.raw_aliases.mark(&owner);
        assert_ne!(base_snapshot, changed.oracle_snapshot());

        let mut changed = clone_match_state(&base);
        changed.raw_views.mark_non_owning(&owner);
        assert_ne!(base_snapshot, changed.oracle_snapshot());

        let mut forward = clone_match_state(&base);
        forward.raw_views.mark(&owner);
        forward.raw_views.mark_non_owning(&other);
        let mut reverse = clone_match_state(&base);
        reverse.raw_views.mark_non_owning(&other);
        reverse.raw_views.mark(&owner);
        assert_ne!(forward.oracle_snapshot(), reverse.oracle_snapshot());

        let mut changed = clone_match_state(&base);
        changed.storage_origins.mark_owned(&owner);
        changed
            .storage_origins
            .mark_origin_source_for_oracle(&owner, other.clone());
        assert_ne!(base_snapshot, changed.oracle_snapshot());

        let mut changed = clone_match_state(&base);
        changed.pending_reallocs.mark(
            &owner,
            &owner,
            &other,
            super::super::model::OwnerStorageExtent::Unknown,
            Vec::new(),
        );
        assert_ne!(base_snapshot, changed.oracle_snapshot());

        let mut changed = clone_match_state(&base);
        changed.variant_owner_effects.unreachable_variants.push(
            super::super::owner_variant::PendingUnreachableVariant {
                result: owner,
                variant: "Err".to_string(),
            },
        );
        assert_ne!(base_snapshot, changed.oracle_snapshot());
    }

    #[test]
    fn match_engine_oracle_snapshot_observes_all_side_effect_channels() {
        let types = TypeCtx::new();
        let summaries = Vec::new();
        let summary_index = super::super::summary::OwnerReturnSummaryIndex::new(&summaries);
        let mut engine = ResourceOwnerCheckEngine {
            function: "oracle",
            types: &types,
            summaries: &summary_index,
            diagnostics: Vec::new(),
            deferred: super::super::report::ResourceOwnerCheckDeferred::default(),
            owner_extent_requirements: Vec::new(),
            memory_span_requirements: Vec::new(),
            params: &[],
            owner_leaf_projection_cache: Default::default(),
        };
        let snapshot = engine.match_oracle_snapshot();
        assert!(snapshot.diagnostics.is_empty());
        assert_eq!(
            snapshot.deferred,
            super::super::report::ResourceOwnerCheckDeferred::default()
        );
        assert!(snapshot.owner_extent_requirements.is_empty());
        assert!(snapshot.memory_span_requirements.is_empty());

        let owner = Place::local("owner".to_string(), TypeId(0));
        engine.diagnostics.push(
            super::super::report::ResourceOwnerDiagnostic::OwnerUnavailable {
                function: "oracle".to_string(),
                operation: ResourceOwnerOperation::Read,
                place: owner.clone(),
                state: OwnerState::Moved,
                extent_mismatch: None,
                span: Span::empty(crate::span::FileId(0), 0),
            },
        );
        assert_ne!(snapshot, engine.match_oracle_snapshot());
        engine.diagnostics.clear();

        engine.deferred.match_merges = 1;
        assert_ne!(snapshot, engine.match_oracle_snapshot());
        engine.deferred.match_merges = 0;

        engine.owner_extent_requirements.push(
            super::super::owner_extent::PendingOwnerExtentRequirement {
                owner,
                expected: super::super::model::OwnerStorageExtent::Unknown,
                operation: ResourceOwnerOperation::Read,
            },
        );
        assert_ne!(snapshot, engine.match_oracle_snapshot());
        engine.owner_extent_requirements.clear();

        engine
            .memory_span_requirements
            .push(super::super::summary::OwnerMemorySpanRequirement {
                span: super::super::host_memory_contract::HostMemorySpan::IovDescriptor {
                    iovs_arg: 0,
                    iov_count_arg: 1,
                },
                args: Vec::new(),
                operation: ResourceOwnerOperation::Read,
            });
        assert_ne!(snapshot, engine.match_oracle_snapshot());
    }

    #[test]
    fn match_engine_effect_delta_excludes_baseline_and_absorbs_in_generic_order() {
        let types = TypeCtx::new();
        let summaries = Vec::new();
        let summary_index = super::super::summary::OwnerReturnSummaryIndex::new(&summaries);
        let make_engine = || ResourceOwnerCheckEngine {
            function: "oracle",
            types: &types,
            summaries: &summary_index,
            diagnostics: Vec::new(),
            deferred: super::super::report::ResourceOwnerCheckDeferred::default(),
            owner_extent_requirements: Vec::new(),
            memory_span_requirements: Vec::new(),
            params: &[],
            owner_leaf_projection_cache: Default::default(),
        };
        let owner = Place::local("owner".to_string(), TypeId(0));
        let diagnostic = super::super::report::ResourceOwnerDiagnostic::OwnerUnavailable {
            function: "oracle".to_string(),
            operation: ResourceOwnerOperation::Read,
            place: owner.clone(),
            state: OwnerState::Moved,
            extent_mismatch: None,
            span: Span::empty(crate::span::FileId(0), 0),
        };
        let extent = super::super::owner_extent::PendingOwnerExtentRequirement {
            owner,
            expected: super::super::model::OwnerStorageExtent::Unknown,
            operation: ResourceOwnerOperation::Read,
        };
        let memory = super::super::summary::OwnerMemorySpanRequirement {
            span: super::super::host_memory_contract::HostMemorySpan::IovDescriptor {
                iovs_arg: 0,
                iov_count_arg: 1,
            },
            args: Vec::new(),
            operation: ResourceOwnerOperation::Read,
        };
        let seed_baseline = |engine: &mut ResourceOwnerCheckEngine<'_>| {
            engine.diagnostics.push(diagnostic.clone());
            engine.deferred.branch_merges = 2;
            engine.deferred.loop_merges = 3;
            engine.deferred.match_merges = 5;
            engine.owner_extent_requirements.push(extent.clone());
            engine.memory_span_requirements.push(memory.clone());
        };
        let mut path_engine = make_engine();
        seed_baseline(&mut path_engine);
        let checkpoint = path_engine.match_engine_effect_checkpoint();
        path_engine.diagnostics.push(diagnostic.clone());
        path_engine.deferred.branch_merges += 7;
        path_engine.deferred.loop_merges += 11;
        path_engine.deferred.match_merges += 13;
        path_engine.owner_extent_requirements.push(extent.clone());
        path_engine.memory_span_requirements.push(memory.clone());

        let delta = path_engine.match_engine_effect_delta(checkpoint);
        assert_eq!(delta.diagnostics, vec![diagnostic.clone()]);
        assert_eq!(delta.deferred.branch_merges, 7);
        assert_eq!(delta.deferred.loop_merges, 11);
        assert_eq!(delta.deferred.match_merges, 13);
        assert_eq!(delta.owner_extent_requirements, vec![extent.clone()]);
        assert_eq!(delta.memory_span_requirements, vec![memory.clone()]);

        let mut parent_engine = make_engine();
        seed_baseline(&mut parent_engine);
        parent_engine.absorb_match_engine_effect_delta(delta);
        assert_eq!(parent_engine.diagnostics, vec![diagnostic.clone(), diagnostic]);
        assert_eq!(parent_engine.deferred.branch_merges, 9);
        assert_eq!(parent_engine.deferred.loop_merges, 14);
        assert_eq!(parent_engine.deferred.match_merges, 18);
        assert_eq!(parent_engine.owner_extent_requirements, vec![extent.clone(), extent]);
        assert_eq!(parent_engine.memory_span_requirements, vec![memory]);
    }

    #[test]
    fn match_engine_effect_accumulator_preserves_child_order_and_memory_uniqueness() {
        let types = TypeCtx::new();
        let summaries = Vec::new();
        let summary_index = super::super::summary::OwnerReturnSummaryIndex::new(&summaries);
        let mut engine = ResourceOwnerCheckEngine {
            function: "oracle",
            types: &types,
            summaries: &summary_index,
            diagnostics: Vec::new(),
            deferred: super::super::report::ResourceOwnerCheckDeferred::default(),
            owner_extent_requirements: Vec::new(),
            memory_span_requirements: Vec::new(),
            params: &[],
            owner_leaf_projection_cache: Default::default(),
        };
        let first = Place::local("first".to_string(), TypeId(0));
        let second = Place::local("second".to_string(), TypeId(0));
        let diagnostic = |place: Place| {
            super::super::report::ResourceOwnerDiagnostic::OwnerUnavailable {
                function: "oracle".to_string(),
                operation: ResourceOwnerOperation::Read,
                place,
                state: OwnerState::Moved,
                extent_mismatch: None,
                span: Span::empty(crate::span::FileId(0), 0),
            }
        };
        let extent = |owner: Place| {
            super::super::owner_extent::PendingOwnerExtentRequirement {
                owner,
                expected: super::super::model::OwnerStorageExtent::Unknown,
                operation: ResourceOwnerOperation::Read,
            }
        };
        let memory = super::super::summary::OwnerMemorySpanRequirement {
            span: super::super::host_memory_contract::HostMemorySpan::IovDescriptor {
                iovs_arg: 0,
                iov_count_arg: 1,
            },
            args: Vec::new(),
            operation: ResourceOwnerOperation::Read,
        };
        let first_delta = OwnerMatchEngineEffectDelta {
            diagnostics: vec![diagnostic(first.clone())],
            deferred: super::super::report::ResourceOwnerCheckDeferred {
                branch_merges: 1,
                loop_merges: 2,
                match_merges: 3,
            },
            owner_extent_requirements: vec![extent(first.clone())],
            memory_span_requirements: vec![memory.clone()],
        };
        let second_delta = OwnerMatchEngineEffectDelta {
            diagnostics: vec![diagnostic(second.clone())],
            deferred: super::super::report::ResourceOwnerCheckDeferred {
                branch_merges: 5,
                loop_merges: 7,
                match_merges: 11,
            },
            owner_extent_requirements: vec![extent(second.clone())],
            memory_span_requirements: vec![memory.clone()],
        };
        let mut effects = OwnerMatchEngineEffectAccumulator::default();
        effects.push(first_delta);
        let mut child_effects = OwnerMatchEngineEffectAccumulator::default();
        child_effects.push(second_delta);
        effects.extend(child_effects);

        effects.absorb_into(&mut engine);

        assert_eq!(
            engine.diagnostics,
            vec![diagnostic(first.clone()), diagnostic(second.clone())]
        );
        assert_eq!(engine.deferred.branch_merges, 6);
        assert_eq!(engine.deferred.loop_merges, 9);
        assert_eq!(engine.deferred.match_merges, 14);
        assert_eq!(
            engine.owner_extent_requirements,
            vec![extent(first), extent(second)]
        );
        assert_eq!(engine.memory_span_requirements, vec![memory]);
    }

    #[test]
    fn generic_match_oracle_runs_post_match_ops_on_retained_state() {
        let types = TypeCtx::new();
        let summaries = Vec::new();
        let summary_index = super::super::summary::OwnerReturnSummaryIndex::new(&summaries);
        let mut engine = ResourceOwnerCheckEngine {
            function: "oracle",
            types: &types,
            summaries: &summary_index,
            diagnostics: Vec::new(),
            deferred: super::super::report::ResourceOwnerCheckDeferred::default(),
            owner_extent_requirements: Vec::new(),
            memory_span_requirements: Vec::new(),
            params: &[],
            owner_leaf_projection_cache: Default::default(),
        };
        engine.deferred.match_merges = 7;
        let output = Place::local("output".to_string(), TypeId(0));
        let scrutinee = Place::local("scrutinee".to_string(), TypeId(0));
        let retained = Place::local("retained".to_string(), TypeId(0));
        let span = Span::empty(crate::span::FileId(0), 0);

        let (state, engine_state) = engine.run_generic_match_oracle(
            empty_match_state(),
            &output,
            &scrutinee,
            &[],
            span,
            &[ResourceOp::StorageOrigin {
                target: retained.clone(),
                origin: super::super::model::StorageOrigin::Owned,
                span,
            }],
        );

        assert_eq!(
            state.storage_origins.0,
            vec![super::super::model::StorageOriginEntry {
                place: retained,
                origin: super::super::model::StorageOrigin::Owned,
            }]
        );
        assert_eq!(engine_state.deferred.match_merges, 7);
        assert!(engine_state.diagnostics.is_empty());
        assert!(engine_state.owner_extent_requirements.is_empty());
        assert!(engine_state.memory_span_requirements.is_empty());
    }

    #[test]
    fn specialized_match_shadow_matches_generic_with_nonempty_arm_and_post_ops() {
        let types = TypeCtx::new();
        let summaries = Vec::new();
        let summary_index = super::super::summary::OwnerReturnSummaryIndex::new(&summaries);
        let make_engine = || ResourceOwnerCheckEngine {
            function: "oracle",
            types: &types,
            summaries: &summary_index,
            diagnostics: Vec::new(),
            deferred: super::super::report::ResourceOwnerCheckDeferred {
                match_merges: 7,
                ..Default::default()
            },
            owner_extent_requirements: Vec::new(),
            memory_span_requirements: Vec::new(),
            params: &[],
            owner_leaf_projection_cache: Default::default(),
        };
        let output = Place::local("output".to_string(), TypeId(0));
        let scrutinee = Place::local("scrutinee".to_string(), TypeId(0));
        let value = Place::local("value".to_string(), TypeId(0));
        let retained = Place::local("retained".to_string(), TypeId(0));
        let span = Span::empty(crate::span::FileId(0), 0);
        let arms = vec![ResourceMatchArm {
            pattern: super::super::model::ResourceMatchPattern::Wildcard,
            bind_local: None,
            bind_source_name: None,
            bind_mode: None,
            ops: Vec::new(),
            value,
            span,
        }];
        let post_ops = vec![ResourceOp::StorageOrigin {
            target: retained,
            origin: super::super::model::StorageOrigin::Owned,
            span,
        }];
        let generic_state = empty_match_state();
        let shadow_state = clone_match_state(&generic_state);

        let generic = make_engine().run_generic_match_oracle(
            generic_state,
            &output,
            &scrutinee,
            &arms,
            span,
            &post_ops,
        );
        let shadow = make_engine().run_specialized_match_shadow_oracle(
            shadow_state,
            &output,
            &scrutinee,
            &arms,
            span,
            &post_ops,
        );

        assert_eq!(generic, shadow);
    }

    #[test]
    fn specialized_match_shadow_skips_unreachable_arm_like_generic() {
        let types = TypeCtx::new();
        let summaries = Vec::new();
        let summary_index = super::super::summary::OwnerReturnSummaryIndex::new(&summaries);
        let make_engine = || ResourceOwnerCheckEngine {
            function: "oracle",
            types: &types,
            summaries: &summary_index,
            diagnostics: Vec::new(),
            deferred: super::super::report::ResourceOwnerCheckDeferred::default(),
            owner_extent_requirements: Vec::new(),
            memory_span_requirements: Vec::new(),
            params: &[],
            owner_leaf_projection_cache: Default::default(),
        };
        let output = Place::local("output".to_string(), types.unit());
        let scrutinee = Place::local("scrutinee".to_string(), types.unit());
        let unreachable_value = Place::local("unreachable_value".to_string(), types.unit());
        let retained_value = Place::local("retained_value".to_string(), types.unit());
        let span = Span::empty(crate::span::FileId(0), 0);
        let arms = vec![
            ResourceMatchArm {
                pattern: super::super::model::ResourceMatchPattern::Variant("Err".to_string()),
                bind_local: None,
                bind_source_name: None,
                bind_mode: None,
                ops: vec![ResourceOp::StorageOrigin {
                    target: unreachable_value.clone(),
                    origin: super::super::model::StorageOrigin::Owned,
                    span,
                }],
                value: unreachable_value,
                span,
            },
            ResourceMatchArm {
                pattern: super::super::model::ResourceMatchPattern::Wildcard,
                bind_local: None,
                bind_source_name: None,
                bind_mode: None,
                ops: vec![ResourceOp::StorageOrigin {
                    target: retained_value.clone(),
                    origin: super::super::model::StorageOrigin::Owned,
                    span,
                }],
                value: retained_value,
                span,
            },
        ];
        let mut generic_state = empty_match_state();
        generic_state
            .variant_owner_effects
            .unreachable_variants
            .push(super::super::owner_variant::PendingUnreachableVariant {
                result: scrutinee.clone(),
                variant: "Err".to_string(),
            });
        assert!(make_engine()
            .prepare_match_arm_path(
                &generic_state.owners,
                &generic_state.function_aliases,
                &generic_state.raw_aliases,
                &generic_state.raw_views,
                &generic_state.storage_origins,
                &generic_state.pending_reallocs,
                &generic_state.variant_owner_effects,
                &scrutinee,
                &arms[0],
                Some(&arms),
                span,
            )
            .is_none());
        assert!(make_engine()
            .prepare_match_arm_path(
                &generic_state.owners,
                &generic_state.function_aliases,
                &generic_state.raw_aliases,
                &generic_state.raw_views,
                &generic_state.storage_origins,
                &generic_state.pending_reallocs,
                &generic_state.variant_owner_effects,
                &scrutinee,
                &arms[1],
                Some(&arms),
                span,
            )
            .is_some());
        let shadow_state = clone_match_state(&generic_state);

        let generic = make_engine().run_generic_match_oracle(
            generic_state,
            &output,
            &scrutinee,
            &arms,
            span,
            &[],
        );
        let shadow = make_engine().run_specialized_match_shadow_oracle(
            shadow_state,
            &output,
            &scrutinee,
            &arms,
            span,
            &[],
        );

        assert_eq!(generic, shadow);
    }

    #[test]
    fn specialized_match_shadow_excludes_never_arm_like_generic() {
        let types = TypeCtx::new();
        let summaries = Vec::new();
        let summary_index = super::super::summary::OwnerReturnSummaryIndex::new(&summaries);
        let make_engine = || ResourceOwnerCheckEngine {
            function: "oracle",
            types: &types,
            summaries: &summary_index,
            diagnostics: Vec::new(),
            deferred: super::super::report::ResourceOwnerCheckDeferred::default(),
            owner_extent_requirements: Vec::new(),
            memory_span_requirements: Vec::new(),
            params: &[],
            owner_leaf_projection_cache: Default::default(),
        };
        let output = Place::local("output".to_string(), types.unit());
        let scrutinee = Place::local("scrutinee".to_string(), types.unit());
        let value = Place::local("never_value".to_string(), types.never());
        let retained = Place::local("retained".to_string(), types.unit());
        let span = Span::empty(crate::span::FileId(0), 0);
        let arms = vec![ResourceMatchArm {
            pattern: super::super::model::ResourceMatchPattern::Wildcard,
            bind_local: None,
            bind_source_name: None,
            bind_mode: None,
            ops: Vec::new(),
            value,
            span,
        }];
        let post_ops = vec![ResourceOp::StorageOrigin {
            target: retained,
            origin: super::super::model::StorageOrigin::Owned,
            span,
        }];
        let generic_state = empty_match_state();
        let mut direct_state = clone_match_state(&generic_state);
        assert!(!make_engine().finalize_match_arm_value(
            &mut direct_state,
            &output,
            &arms[0].value,
            span,
        ));
        let shadow_state = clone_match_state(&generic_state);

        let generic = make_engine().run_generic_match_oracle(
            generic_state,
            &output,
            &scrutinee,
            &arms,
            span,
            &post_ops,
        );
        let shadow = make_engine().run_specialized_match_shadow_oracle(
            shadow_state,
            &output,
            &scrutinee,
            &arms,
            span,
            &post_ops,
        );

        assert_eq!(generic, shadow);
    }

    #[test]
    fn prepare_match_arm_path_rejects_reserved_bind_source() {
        let mut types = TypeCtx::new();
        let unit = types.unit();
        let owner_ty = types.box_ty(unit);
        let summaries = Vec::new();
        let summary_index = super::super::summary::OwnerReturnSummaryIndex::new(&summaries);
        let mut engine = ResourceOwnerCheckEngine {
            function: "oracle",
            types: &types,
            summaries: &summary_index,
            diagnostics: Vec::new(),
            deferred: super::super::report::ResourceOwnerCheckDeferred::default(),
            owner_extent_requirements: Vec::new(),
            memory_span_requirements: Vec::new(),
            params: &[],
            owner_leaf_projection_cache: Default::default(),
        };
        let scrutinee = Place::local("scrutinee".to_string(), unit);
        let bind_local = Place::local("payload".to_string(), owner_ty);
        let reserved_source = scrutinee.clone().with_projection(
            super::super::model::PlaceProjection::EnumPayload {
                variant: "Ok".to_string(),
            },
            owner_ty,
        );
        let arm = ResourceMatchArm {
            pattern: super::super::model::ResourceMatchPattern::Variant("Ok".to_string()),
            bind_local: Some(bind_local),
            bind_source_name: None,
            bind_mode: Some(super::super::model::ResourceMatchBindMode::Owned),
            ops: Vec::new(),
            value: Place::local("value".to_string(), unit),
            span: Span::empty(crate::span::FileId(0), 0),
        };
        let mut state = empty_match_state();
        state.variant_owner_effects.consumptions.push(
            super::super::owner_variant::PendingVariantOwnerConsumption {
                result: scrutinee.clone(),
                variant: "Ok".to_string(),
                arg: reserved_source.clone(),
                suffix: Vec::new(),
                ty: owner_ty,
                extent: None,
            },
        );

        assert!(engine
            .prepare_match_arm_path(
                &state.owners,
                &state.function_aliases,
                &state.raw_aliases,
                &state.raw_views,
                &state.storage_origins,
                &state.pending_reallocs,
                &state.variant_owner_effects,
                &scrutinee,
                &arm,
                None,
                arm.span,
            )
            .is_some());
        assert!(matches!(
            engine.diagnostics.as_slice(),
            [super::super::report::ResourceOwnerDiagnostic::OwnerUnavailable {
                operation: ResourceOwnerOperation::MatchValue,
                place,
                ..
            }] if *place == reserved_source
        ));
    }
}

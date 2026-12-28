extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;


use super::collection_slot_payload_tracking::{
    collection_slot_lifecycle_event_needs_tracking, collection_slot_payload_type_needs_tracking,
};
use super::collection_slot_summary_build_drop_traversal::collect_summary_drop_traversal_op;
use super::collection_slot_summary_build_event::collect_summary_event_op;
use super::collection_slot_summary_build_nested::{
    apply_summary_condition_fact, collect_nested_summary_ops,
    collect_nested_summary_ops_from_state, collect_nested_summary_ops_with_condition,
    collect_nested_summary_path, collect_nested_summary_path_from_state, push_merge_summary,
};
use super::collection_slot_summary_build_range_bound::loop_entry_bound;
use super::collection_slot_summary_build_range_certificate::loop_drop_traversal_range_certificates;
use super::collection_slot_summary_build_state::CollectionSlotSummaryBuildState;
use super::collection_slot_summary_build_transform_range::{
    borrowed_transform_prefix, collect_summary_transform_range_op,
    loop_transform_range_certificates, transform_range_certificate_candidate_for_op,
};
use super::collection_slot_summary_match_state::collection_slot_summary_match_arm_entry_state;
use super::collection_slot_summary_model::{
    CollectionSlotLifecycleFunctionSummaryIndex, CollectionSlotLifecycleSummaryOp,
    CollectionSlotLifecycleSummaryRelocateProof,
};
use super::collection_slot_summary_target::summary_place_for_params_with_aliases;
use super::collection_slot_summary_translate::{
    collect_direct_call_summary_ops, collect_indirect_call_summary_ops,
};
use super::drop_point_path::ResourceDropPointPath;
use super::initialized::ResourceCheckEngine;
use super::initialized_path_state::{
    merge_path_alternatives_into, ResourceCheckState,
};
use super::model::{ResourceBlockId, ResourceLocal, ResourceOp};
use super::report::ResourceCheckOperation;

// 同一スレッドの要約計算中に処理した通常命令を数える。入れ子の各経路も含む。
#[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
std::thread_local! {
    static LEAF_VISITS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

#[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
pub(super) fn take_leaf_visits() -> usize {
    LEAF_VISITS.with(|count| count.replace(0))
}

pub(super) fn collect_summary_ops_from_ops(
    out: &mut Vec<CollectionSlotLifecycleSummaryOp>,
    engine: &mut ResourceCheckEngine<'_>,
    state: &mut CollectionSlotSummaryBuildState,
    params: &[ResourceLocal],
    collection_slot_summaries: &CollectionSlotLifecycleFunctionSummaryIndex<'_>,
    ops: &[ResourceOp],
) {
    #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
    let mut leaf_visits = 0;
    for op in ops {
        let mut pending_range_certificates = if let ResourceOp::Loop {
            condition_ops,
            condition_fact,
            body_ops,
            ..
        } = op
        {
            loop_drop_traversal_range_certificates(
                engine,
                state,
                condition_ops,
                condition_fact.as_ref(),
                body_ops,
            )
        } else {
            Vec::new()
        };
        let mut pending_transform_range_certificates = if let ResourceOp::Loop {
            condition_ops,
            condition_fact,
            body_ops,
            ..
        } = op
        {
            loop_transform_range_certificates(
                engine,
                state,
                condition_ops,
                condition_fact.as_ref(),
                body_ops,
            )
        } else {
            Vec::new()
        };
        if !collect_summary_control_ops_and_apply_state(
            out,
            engine,
            state,
            params,
            collection_slot_summaries,
            op,
        ) {
            collect_summary_ops_from_op(out, engine, state, params, collection_slot_summaries, op);
            apply_summary_leaf_state(engine, state, op);
            #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
            {
                leaf_visits += 1;
            }
        }
        state.retain_drop_traversal_range_certificates_after_op(engine.types, op);
        state.retain_transform_range_certificates_after_op(engine.types, op);
        state
            .drop_traversal_range_certificates
            .append(&mut pending_range_certificates);
        state
            .transform_range_certificates
            .append(&mut pending_transform_range_certificates);
        engine.auto_drop_points.clear();
    }
    #[cfg(all(not(target_os = "none"), not(target_arch = "wasm32")))]
    if super::timing::compile_stage_timing_enabled() {
        LEAF_VISITS.with(|count| count.set(count.get() + leaf_visits));
    }
}

fn collect_summary_control_ops_and_apply_state(
    out: &mut Vec<CollectionSlotLifecycleSummaryOp>,
    engine: &mut ResourceCheckEngine<'_>,
    state: &mut CollectionSlotSummaryBuildState,
    params: &[ResourceLocal],
    collection_slot_summaries: &CollectionSlotLifecycleFunctionSummaryIndex<'_>,
    op: &ResourceOp,
) -> bool {
    match op {
        ResourceOp::Branch {
            output,
            condition_fact,
            then_ops,
            then_value,
            else_ops,
            else_value,
            span,
            ..
        } => {
            let pre_state = state.clone();
            let mut then_state = pre_state.clone();
            apply_summary_condition_fact(&mut then_state, condition_fact.as_ref(), true);
            let (then_summary_ops, then_state) = collect_nested_summary_path_from_state(
                engine,
                then_state,
                params,
                collection_slot_summaries,
                then_ops,
            );
            let mut else_state = pre_state;
            apply_summary_condition_fact(&mut else_state, condition_fact.as_ref(), false);
            let (else_summary_ops, else_state) = collect_nested_summary_path_from_state(
                engine,
                else_state,
                params,
                collection_slot_summaries,
                else_ops,
            );
            push_merge_summary(out, vec![then_summary_ops, else_summary_ops]);
            let mut paths = Vec::new();
            let mut paths_available = true;
            if !summary_place_is_never(engine, then_value) {
                paths.extend(engine.transfer_control_value_path_states(
                    vec![summary_state_to_resource_state(then_state)],
                    then_value,
                    output,
                    ResourceCheckOperation::BranchValue,
                    *span,
                    &mut paths_available,
                ));
            }
            if !summary_place_is_never(engine, else_value) {
                paths.extend(engine.transfer_control_value_path_states(
                    vec![summary_state_to_resource_state(else_state)],
                    else_value,
                    output,
                    ResourceCheckOperation::BranchValue,
                    *span,
                    &mut paths_available,
                ));
            }
            merge_summary_control_paths(state, paths);
            engine.path_alternatives = Default::default();
            true
        }
        ResourceOp::Loop {
            condition_ops,
            condition_fact,
            body_ops,
            ..
        } => {
            let (condition_summary_ops, mut condition_state) = collect_nested_summary_path(
                engine,
                state,
                params,
                collection_slot_summaries,
                condition_ops,
            );
            let mut exit_state = condition_state.clone();
            apply_summary_condition_fact(&mut exit_state, condition_fact.as_ref(), false);
            apply_summary_condition_fact(&mut condition_state, condition_fact.as_ref(), true);
            let (body_summary_ops, body_state) = collect_nested_summary_path_from_state(
                engine,
                condition_state,
                params,
                collection_slot_summaries,
                body_ops,
            );
            if !condition_summary_ops.is_empty() || !body_summary_ops.is_empty() {
                out.push(CollectionSlotLifecycleSummaryOp::Loop {
                    entry_bound: loop_entry_bound(engine, &state.raw_aliases, params, op),
                    borrowed_prefix: borrowed_transform_prefix(
                        engine,
                        state,
                        params,
                        op,
                        &condition_summary_ops,
                        &body_summary_ops,
                    ),
                    condition_ops: condition_summary_ops,
                    body_ops: body_summary_ops,
                });
            }
            merge_summary_control_paths(
                state,
                vec![
                    summary_state_to_resource_state(exit_state),
                    summary_state_to_resource_state(body_state),
                ],
            );
            engine.path_alternatives = Default::default();
            true
        }
        ResourceOp::Match {
            output,
            scrutinee,
            arms,
            ..
        } => {
            let mut summary_paths = Vec::new();
            let mut state_paths = Vec::new();
            let mut paths_available = true;
            for arm in arms {
                let Some(arm_state) = collection_slot_summary_match_arm_entry_state(
                    engine, state, scrutinee, arm,
                ) else {
                    continue;
                };
                let (arm_summary_ops, arm_state) = collect_nested_summary_path_from_state(
                    engine,
                    arm_state,
                    params,
                    collection_slot_summaries,
                    &arm.ops,
                );
                summary_paths.push(arm_summary_ops);
                if summary_place_is_never(engine, &arm.value) {
                    continue;
                }
                state_paths.extend(engine.transfer_control_value_path_states(
                    vec![summary_state_to_resource_state(arm_state)],
                    &arm.value,
                    output,
                    ResourceCheckOperation::MatchValue,
                    arm.span,
                    &mut paths_available,
                ));
            }
            push_merge_summary(out, summary_paths);
            merge_summary_control_paths(state, state_paths);
            engine.path_alternatives = Default::default();
            true
        }
        _ => false,
    }
}

/// 分岐、反復、パターン照合の状態は各経路を集約した時点で確定する。
/// その他の命令には現在の状態を直接渡し、命令ごとの状態表の複製を避ける。
pub(super) fn apply_summary_leaf_state(
    engine: &mut ResourceCheckEngine<'_>,
    state: &mut CollectionSlotSummaryBuildState,
    op: &ResourceOp,
) {
    debug_assert!(!matches!(op, ResourceOp::Branch { .. } | ResourceOp::Loop { .. } | ResourceOp::Match { .. }));
    engine.check_ops(
        &mut state.cells,
        &mut state.collection_slots,
        &mut state.raw_aliases,
        &mut state.function_aliases,
        &mut state.pending_reallocs,
        &mut state.variant_initializations,
        core::slice::from_ref(op),
        ResourceDropPointPath {
            block: ResourceBlockId(usize::MAX),
            steps: Vec::new(),
        },
    );
    apply_summary_transform_range_state(engine, state, op);
    engine.path_alternatives = Default::default();
}

fn merge_summary_control_paths(
    state: &mut CollectionSlotSummaryBuildState,
    paths: Vec<ResourceCheckState>,
) {
    if paths.is_empty() {
        return;
    }
    merge_path_alternatives_into(
        &paths,
        &mut state.cells,
        &mut state.collection_slots,
        &mut state.raw_aliases,
        &mut state.function_aliases,
        &mut state.pending_reallocs,
        &mut state.variant_initializations,
    );
}

fn apply_summary_transform_range_state(
    engine: &mut ResourceCheckEngine<'_>,
    state: &mut CollectionSlotSummaryBuildState,
    op: &ResourceOp,
) {
    let ResourceOp::CollectionSlotTransformRange {
        source_storage,
        source_initialized_count,
        output_storage,
        output_initialized_count,
        expected_ty,
        span,
    } = op
    else {
        return;
    };
    if !collection_slot_payload_type_needs_tracking(engine.types, *expected_ty) {
        return;
    }
    let Some(candidate) = transform_range_certificate_candidate_for_op(
        state,
        source_storage,
        source_initialized_count,
        output_storage,
        output_initialized_count,
        *expected_ty,
    ) else {
        return;
    };
    engine.apply_certified_collection_slot_transform_range_with_aliases(
        &mut state.cells,
        &mut state.collection_slots,
        &state.raw_aliases,
        &candidate.source_storage,
        &candidate.source_initialized_count,
        &candidate.output_storage,
        &candidate.output_initialized_count,
        candidate.expected_ty,
        candidate.certificate,
        *span,
    );
}

fn summary_state_to_resource_state(state: CollectionSlotSummaryBuildState) -> ResourceCheckState {
    ResourceCheckState::new(
        state.cells,
        state.collection_slots,
        state.raw_aliases,
        state.function_aliases,
        state.pending_reallocs,
        state.variant_initializations,
    )
}

fn summary_place_is_never(engine: &ResourceCheckEngine<'_>, place: &super::model::Place) -> bool {
    engine.place_is_never(place)
}

pub(super) fn collect_summary_ops_from_op(
    out: &mut Vec<CollectionSlotLifecycleSummaryOp>,
    engine: &ResourceCheckEngine<'_>,
    state: &CollectionSlotSummaryBuildState,
    params: &[ResourceLocal],
    collection_slot_summaries: &CollectionSlotLifecycleFunctionSummaryIndex<'_>,
    op: &ResourceOp,
) {
    match op {
        ResourceOp::CollectionSlotLifecycle { target, event, .. } => {
            if !collection_slot_lifecycle_event_needs_tracking(engine.types, *event) {
                return;
            }
            collect_summary_event_op(out, engine, state, params, target, *event);
        }
        ResourceOp::CollectionStorageRelocate {
            old_storage,
            new_storage,
            ..
        } => {
            let old_storage_place = state
                .raw_aliases
                .canonicalize_owner_cell_address(old_storage);
            let new_storage_place = state
                .raw_aliases
                .canonicalize_owner_cell_address(new_storage);
            if !state
                .pending_reallocs
                .certified_storage_relocation_available(&old_storage_place, &new_storage_place)
            {
                return;
            }
            if let (Some(old_storage), Some(new_storage)) = (
                summary_place_for_params_with_aliases(
                    params,
                    &state.raw_aliases,
                    &old_storage_place,
                ),
                summary_place_for_params_with_aliases(
                    params,
                    &state.raw_aliases,
                    &new_storage_place,
                ),
            ) {
                out.push(CollectionSlotLifecycleSummaryOp::Relocate {
                    old_storage,
                    new_storage,
                    proof: CollectionSlotLifecycleSummaryRelocateProof::RawStorageRelocation,
                });
            }
        }
        ResourceOp::CollectionSlotDropTraversal {
            storage,
            initialized_count,
            expected_ty,
            ..
        } => {
            if !collection_slot_payload_type_needs_tracking(engine.types, *expected_ty) {
                return;
            }
            collect_summary_drop_traversal_op(
                out,
                engine,
                state,
                params,
                storage,
                initialized_count,
                *expected_ty,
            );
        }
        ResourceOp::CollectionSlotTransformRange {
            source_storage,
            source_initialized_count,
            output_storage,
            output_initialized_count,
            expected_ty,
            ..
        } => {
            if !collection_slot_payload_type_needs_tracking(engine.types, *expected_ty) {
                return;
            }
            collect_summary_transform_range_op(
                out,
                state,
                params,
                source_storage,
                source_initialized_count,
                output_storage,
                output_initialized_count,
                *expected_ty,
            );
        }
        ResourceOp::Call { target, args, .. } => {
            collect_direct_call_summary_ops(
                out,
                engine,
                target,
                args,
                params,
                state,
                collection_slot_summaries,
            );
        }
        ResourceOp::IndirectCall { callee, args, .. } => {
            collect_indirect_call_summary_ops(
                out,
                engine,
                state,
                callee,
                args,
                params,
                collection_slot_summaries,
            );
        }
        ResourceOp::Branch {
            condition_fact,
            then_ops,
            else_ops,
            ..
        } => {
            let then_path = collect_nested_summary_ops_with_condition(
                engine,
                state,
                params,
                collection_slot_summaries,
                condition_fact.as_ref(),
                true,
                then_ops,
            );
            let else_path = collect_nested_summary_ops_with_condition(
                engine,
                state,
                params,
                collection_slot_summaries,
                condition_fact.as_ref(),
                false,
                else_ops,
            );
            push_merge_summary(out, vec![then_path, else_path]);
        }
        ResourceOp::Loop {
            condition_ops,
            condition_fact,
            body_ops,
            ..
        } => {
            let (condition_ops, mut condition_state) = collect_nested_summary_path(
                engine,
                state,
                params,
                collection_slot_summaries,
                condition_ops,
            );
            apply_summary_condition_fact(&mut condition_state, condition_fact.as_ref(), true);
            let body_ops = collect_nested_summary_ops_from_state(
                engine,
                condition_state,
                params,
                collection_slot_summaries,
                body_ops,
            );
            if !condition_ops.is_empty() || !body_ops.is_empty() {
                out.push(CollectionSlotLifecycleSummaryOp::Loop {
                    entry_bound: loop_entry_bound(engine, &state.raw_aliases, params, op),
                    borrowed_prefix: borrowed_transform_prefix(
                        engine,
                        state,
                        params,
                        op,
                        &condition_ops,
                        &body_ops,
                    ),
                    condition_ops,
                    body_ops,
                });
            }
        }
        ResourceOp::Match {
            scrutinee, arms, ..
        } => {
            let mut paths = Vec::new();
            for arm in arms {
                let Some(arm_state) =
                    collection_slot_summary_match_arm_entry_state(engine, state, scrutinee, arm)
                else {
                    continue;
                };
                paths.push(collect_nested_summary_ops(
                    engine,
                    &arm_state,
                    params,
                    collection_slot_summaries,
                    &arm.ops,
                ));
            }
            push_merge_summary(out, paths);
        }
        ResourceOp::DeclareLocal { .. }
        | ResourceOp::Read { .. }
        | ResourceOp::Assign { .. }
        | ResourceOp::Borrow { .. }
        | ResourceOp::Move { .. }
        | ResourceOp::Drop { .. }
        | ResourceOp::EndScope { .. }
        | ResourceOp::CallEffect { .. }
        | ResourceOp::FunctionValue { .. }
        | ResourceOp::RawMemory { .. }
        | ResourceOp::RawAddressAlias { .. }
        | ResourceOp::RawAddressView { .. }
        | ResourceOp::StorageOrigin { .. }
        | ResourceOp::Construct { .. }
        | ResourceOp::Expr { .. } => {}
    }
}

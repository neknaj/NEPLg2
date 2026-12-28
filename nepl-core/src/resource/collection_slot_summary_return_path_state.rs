extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

use super::collection_slot_summary_build_ops::collect_summary_ops_from_op;
use super::collection_slot_summary_build_range_certificate::loop_drop_traversal_range_certificates;
use super::collection_slot_summary_build_state::CollectionSlotSummaryBuildState;
use super::collection_slot_summary_build_transform_range::{
    loop_transform_range_certificates, transform_range_certificate_candidate_for_op,
};
use super::collection_slot_summary_return_path_condition::translate_return_path_preconditions_for_call;
use super::collection_slot_summary_return_path_control::{
    branch_return_path_states, match_return_path_states,
};
use super::collection_slot_summary_return_path_model::ReturnPathBuildState;
use super::collection_slot_summary_translate::translate_summary_ops_through_args;
use super::drop_point_path::ResourceDropPointPath;
use super::initialized::ResourceCheckEngine;
use super::initialized_path_state::ResourceCheckState;
use super::initialized_summary_engine::summary_check_engine;
use super::model::{ResourceBlockId, ResourceCallTarget, ResourceLocal, ResourceOp};

pub(super) fn return_path_states_after_ops(
    engine: &ResourceCheckEngine<'_>,
    params: &[ResourceLocal],
    start: ReturnPathBuildState,
    ops: &[ResourceOp],
) -> Vec<ReturnPathBuildState> {
    let mut paths = vec![start];
    for op in ops {
        match op {
            ResourceOp::Expr { .. }
            | ResourceOp::DeclareLocal { .. }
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
            | ResourceOp::CollectionSlotLifecycle { .. }
            | ResourceOp::CollectionStorageRelocate { .. }
            | ResourceOp::CollectionSlotDropTraversal { .. }
            | ResourceOp::CollectionSlotTransformRange { .. }
            | ResourceOp::Construct { .. } => {
                // 経路を分けない命令には、それぞれの経路が所有する状態表を直接渡す。
                // 命令の入力に依存する操作を先に記録し、検査後に証明の有効期間を更新する。
                for path in &mut paths {
                    collect_summary_ops_from_op(
                        &mut path.ops,
                        engine,
                        &path.state,
                        params,
                        engine.collection_slot_summaries,
                        op,
                    );
                    let alternatives = advance_checked_state(engine, &mut path.state, op);
                    debug_assert!(alternatives.is_none());
                    update_return_path_certificates(engine, &mut path.state, op);
                }
            }
            ResourceOp::Branch { .. }
            | ResourceOp::Match { .. }
            | ResourceOp::Call { .. }
            | ResourceOp::IndirectCall { .. }
            | ResourceOp::Loop { .. } => {
                let mut next = Vec::new();
                for path in paths {
                    next.extend(split_return_paths(engine, params, path, op));
                }
                paths = next;
            }
        }
    }
    paths
}

fn split_return_paths(
    engine: &ResourceCheckEngine<'_>,
    params: &[ResourceLocal],
    mut path: ReturnPathBuildState,
    op: &ResourceOp,
) -> Vec<ReturnPathBuildState> {
    if let Some(paths) = direct_call_return_paths(engine, params, &path, op) {
        return paths;
    }
    match op {
        ResourceOp::Branch {
            output,
            condition,
            condition_fact,
            then_ops,
            then_value,
            else_ops,
            else_value,
            span,
        } => branch_return_path_states(
            engine,
            params,
            path,
            output,
            condition,
            condition_fact,
            then_ops,
            then_value,
            else_ops,
            else_value,
            *span,
        ),
        ResourceOp::Match {
            output,
            scrutinee,
            scrutinee_is_borrow_target,
            arms,
            span,
        } => match_return_path_states(
            engine,
            params,
            path,
            output,
            scrutinee,
            *scrutinee_is_borrow_target,
            arms,
            *span,
        ),
        _ => {
            debug_assert!(matches!(
                op,
                ResourceOp::Loop { .. } | ResourceOp::Call { .. } | ResourceOp::IndirectCall { .. }
            ));
            collect_summary_ops_from_op(
                &mut path.ops,
                engine,
                &path.state,
                params,
                engine.collection_slot_summaries,
                op,
            );
            let mut states = checked_summary_states_after_op(engine, &path.state, op);
            // 検査に後続状態がない場合は従来どおり入力を保つ。複数の経路がある場合に
            // 限り共通の前提条件と記録済み操作を複製し、最後の経路に元の領域を渡す。
            let Some(last) = states.pop() else {
                return vec![path];
            };
            let mut result = Vec::with_capacity(states.len() + 1);
            for state in states {
                result.push(ReturnPathBuildState {
                    state,
                    transfers: path.transfers.clone(),
                    preconditions: path.preconditions.clone(),
                    ops: path.ops.clone(),
                });
            }
            path.state = last;
            result.push(path);
            result
        }
    }
}

/// 呼び出し先の要素操作を呼び出し側の引数へ投影する。成功時だけの
/// 書き込みを失敗経路にも適用しないよう、前提条件と操作を同じ経路から取る。
fn direct_call_return_paths(
    engine: &ResourceCheckEngine<'_>,
    params: &[ResourceLocal],
    path: &ReturnPathBuildState,
    op: &ResourceOp,
) -> Option<Vec<ReturnPathBuildState>> {
    let ResourceOp::Call {
        output,
        target,
        args,
        effect,
        span,
        ..
    } = op
    else {
        return None;
    };
    let ResourceCallTarget::User { name, .. } = target else {
        return None;
    };
    let summary = engine.collection_slot_summaries.get(name)?;
    if params.is_empty()
        || !summary
            .return_paths
            .iter()
            .any(|p| !p.ops.is_empty() || !p.return_transfers.is_empty())
    {
        return None;
    }
    // ローカルな要素だけを操作する呼び出しには通常の経路数制限を適用する。
    let mut translated = Vec::with_capacity(summary.return_paths.len());
    let mut forwarded = Vec::with_capacity(summary.return_paths.len());
    for callee_path in &summary.return_paths {
        forwarded.push(
            super::collection_slot_summary_return_path_call::forwarded_storage(
                engine,
                params,
                path,
                args,
                output,
                &callee_path.return_transfers,
            ),
        );
        let mut ops = Vec::new();
        translate_summary_ops_through_args(
            &mut ops,
            engine,
            args,
            params,
            &path.state,
            &callee_path.ops,
        );
        translated.push(ops);
    }
    if translated.iter().all(Vec::is_empty) && forwarded.iter().all(Vec::is_empty) {
        return None;
    }
    let mut checked = path.state.clone();
    let mut path_engine = summary_check_engine(engine);
    let states = path_engine.check_direct_call_paths(
        &mut checked.cells,
        &mut checked.collection_slots,
        &mut checked.raw_aliases,
        &checked.function_aliases,
        &mut checked.pending_reallocs,
        &mut checked.variant_initializations,
        output,
        target,
        args,
        effect,
        *span,
    )?;
    let mut out = Vec::new();
    for (index, state) in states {
        let callee_path = &summary.return_paths[index];
        let mut ops = path.ops.clone();
        ops.append(&mut translated[index]);
        let mut preconditions = path.preconditions.clone();
        translate_return_path_preconditions_for_call(
            &mut preconditions,
            engine,
            args,
            params,
            &path.state.raw_aliases,
            &callee_path.preconditions,
        );
        let mut transfers = path.transfers.clone();
        transfers.append(&mut forwarded[index]);
        out.push(ReturnPathBuildState {
            transfers,
            state: summary_state_from_check_state(state),
            preconditions,
            ops,
        });
    }
    Some(out)
}

fn checked_summary_states_after_op(
    engine: &ResourceCheckEngine<'_>,
    state: &CollectionSlotSummaryBuildState,
    op: &ResourceOp,
) -> Vec<CollectionSlotSummaryBuildState> {
    let pending_range_certificates =
        loop_drop_traversal_certificates_after_op(engine, state, op);
    let pending_transform_range_certificates =
        loop_transform_range_certificates_after_op(engine, state, op);
    let mut checked = state.clone();
    let mut states = match advance_checked_state(engine, &mut checked, op) {
        Some(alternatives) => alternatives
            .into_iter()
            .map(summary_state_from_check_state)
            .collect(),
        None => vec![checked],
    };
    for state in &mut states {
        update_return_path_certificates(engine, state, op);
        state
            .drop_traversal_range_certificates
            .extend(pending_range_certificates.iter().cloned());
        state
            .transform_range_certificates
            .extend(pending_transform_range_certificates.iter().cloned());
    }
    states
}

fn update_return_path_certificates(
    engine: &ResourceCheckEngine<'_>,
    state: &mut CollectionSlotSummaryBuildState,
    op: &ResourceOp,
) {
    apply_return_path_transform_range_state(engine, state, op);
    state.retain_drop_traversal_range_certificates_after_op(engine.types, op);
    state.retain_transform_range_certificates_after_op(engine.types, op);
}

fn loop_drop_traversal_certificates_after_op(
    engine: &ResourceCheckEngine<'_>,
    state: &CollectionSlotSummaryBuildState,
    op: &ResourceOp,
) -> Vec<super::collection_slot_summary_build_state::CollectionSlotDropTraversalRangeCertificateCandidate>
{
    let ResourceOp::Loop {
        condition_ops,
        condition_fact,
        body_ops,
        ..
    } = op
    else {
        return Vec::new();
    };
    loop_drop_traversal_range_certificates(
        engine,
        state,
        condition_ops,
        condition_fact.as_ref(),
        body_ops,
    )
}

fn loop_transform_range_certificates_after_op(
    engine: &ResourceCheckEngine<'_>,
    state: &CollectionSlotSummaryBuildState,
    op: &ResourceOp,
) -> Vec<super::collection_slot_summary_build_state::CollectionSlotTransformRangeCertificateCandidate>
{
    let ResourceOp::Loop {
        condition_ops,
        condition_fact,
        body_ops,
        ..
    } = op
    else {
        return Vec::new();
    };
    loop_transform_range_certificates(
        engine,
        state,
        condition_ops,
        condition_fact.as_ref(),
        body_ops,
    )
}

fn apply_return_path_transform_range_state(
    engine: &ResourceCheckEngine<'_>,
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
    let mut path_engine = summary_check_engine(engine);
    path_engine.apply_certified_collection_slot_transform_range_with_aliases(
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

fn advance_checked_state(
    engine: &ResourceCheckEngine<'_>,
    checked: &mut CollectionSlotSummaryBuildState,
    op: &ResourceOp,
) -> Option<Vec<ResourceCheckState>> {
    let mut path_engine = summary_check_engine(engine);
    path_engine.check_op(
        &mut checked.cells,
        &mut checked.collection_slots,
        &mut checked.raw_aliases,
        &mut checked.function_aliases,
        &mut checked.pending_reallocs,
        &mut checked.variant_initializations,
        op,
        ResourceDropPointPath {
            block: ResourceBlockId(usize::MAX),
            steps: Vec::new(),
        },
    );
    path_engine.path_alternatives.into_feasible_states()
}

fn summary_state_from_check_state(state: ResourceCheckState) -> CollectionSlotSummaryBuildState {
    CollectionSlotSummaryBuildState {
        cells: state.cells,
        collection_slots: state.collection_slots,
        raw_aliases: state.raw_aliases,
        function_aliases: state.function_aliases,
        pending_reallocs: state.pending_reallocs,
        variant_initializations: state.variant_initializations,
        drop_traversal_range_certificates: Vec::new(),
        transform_range_certificates: Vec::new(),
    }
}

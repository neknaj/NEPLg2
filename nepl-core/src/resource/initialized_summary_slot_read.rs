extern crate alloc;

use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId};

use super::collection_slot_drop_proof::CollectionSlotDropObligation;
use super::collection_slot_lifecycle::CollectionSlotLifecycleEvent;
use super::collection_slot_owner_transfer::CollectionSlotOwnerTransferObligation;
use super::collection_slot_payload_tracking::collection_slot_payload_type_needs_tracking;
use super::collection_slot_summary_build_event::collect_summary_event_op;
use super::collection_slot_summary_build_ops::{apply_summary_leaf_state, collect_summary_ops_from_ops};
use super::collection_slot_summary_build_range_preserve_witness_op::unsafe_load_call_matches_raw_load;
use super::collection_slot_summary_build_state::CollectionSlotSummaryBuildState;
use super::collection_slot_summary_model::{
    CollectionSlotInitializedRangeDropTraversalProof, CollectionSlotLifecycleSummaryDropProof,
    CollectionSlotLifecycleSummaryDropTraversalCoverage, CollectionSlotLifecycleSummaryEventProof,
    CollectionSlotLifecycleSummaryOp, CollectionSlotLifecycleSummaryOwnerTransferProof,
};
use super::initialized::ResourceCheckEngine;
use super::initialized_summary_engine::summary_check_engine;
use super::initialized_summary_variant_model::RawCellInitializationVariantParamRequirement;
use super::initialized_summary_read_guard::Operand;
use super::model::{
    EffectOp, Place, RawMemoryOp, ResourceCallTarget, ResourceFunction, ResourceOp, ResourceTerminator,
};
use super::summary_projection::{SummaryOffset, SummaryPlace, SummaryProjection};

/// 同一の不変な命令列を走査する間だけ有効な、読み出し命令と要素の対応。
/// 出力フィールドへの借用で命令の出現を識別する。位置、型、出力の値が全て等しい
/// 別の命令には適用しない。ポインタは要約やキャッシュに保存しない。
pub(super) struct CertifiedSlotRead<'a> {
    output: &'a Place,
    call_output: Option<&'a Place>,
    target: SummaryPlace,
    traversal: bool,
}

impl CertifiedSlotRead<'_> {
    pub(super) fn covers(
        &self,
        types: &TypeCtx,
        output: &Place,
        reads: &[RawCellInitializationVariantParamRequirement],
    ) -> bool {
        (core::ptr::eq(self.output, output)
            || self.call_output.is_some_and(|call| core::ptr::eq(call, output)))
            && !reads.is_empty()
            && reads.iter().all(|read| {
                read.variant.is_none()
                    && read.byte_count.is_none()
                    && read.param_index == self.target.parameter_index
                    && types.same_type(read.ty, self.output.ty)
                    && if self.traversal {
                        traversal_projection(&read.suffix, &self.target.suffix)
                    } else {
                        same_projection(&read.suffix, &self.target.suffix)
                    }
            })
    }
}

/// オフセット 0 だけを正規化する。未知の位置を含む二つの射影が構造上等しくても、
/// 同じ要素を指す証明にはならない。
fn same_projection(left: &[SummaryProjection], right: &[SummaryProjection]) -> bool {
    fn precise(suffix: &[SummaryProjection]) -> bool {
        suffix.iter().all(|projection| match projection {
            SummaryProjection::StorageOffset(offset) => match offset {
                SummaryOffset::Unknown => false,
                SummaryOffset::Known(_) => true,
                SummaryOffset::Symbolic { place }
                | SummaryOffset::ScaledSymbolic { place, .. }
                | SummaryOffset::Offset { place, .. }
                | SummaryOffset::ScaledOffset { place, .. } => precise(&place.suffix),
            },
            _ => true,
        })
    }
    fn nonzero(projection: &&SummaryProjection) -> bool {
        !matches!(projection, SummaryProjection::StorageOffset(SummaryOffset::Known(0)))
    }
    precise(left) && left.iter().filter(nonzero).eq(right.iter().filter(nonzero))
}

/// ループ内の添字は仮引数に射影できない。添字の位置と倍率は既に
/// 破棄または変換の範囲証明で検査するため、最後の一要素分だけを除いて比較する。
fn traversal_projection(read: &[SummaryProjection], storage: &[SummaryProjection]) -> bool {
    let Some((SummaryProjection::Deref, address)) = read.split_last() else { return false };
    match address.split_last() {
        Some((SummaryProjection::StorageOffset(SummaryOffset::Unknown), base)) => {
            same_projection(base, storage)
        }
        _ => same_projection(address, storage),
    }
}

/// 旧値を取り出した証明か、その値を実際に破棄した証明だけを受け付ける。
/// 新しい値の書き込みや要素の状態だけを調べた場合には読み出しの事前条件を保持する。
fn loaded_type(proof: CollectionSlotLifecycleSummaryEventProof) -> Option<TypeId> {
    use CollectionSlotLifecycleSummaryOwnerTransferProof::ValueFlow;
    use CollectionSlotOwnerTransferObligation::{MoveOutAndStoreValue, MoveOutValue};
    match (proof.owner_transfer, proof.slot_drop) {
        (ValueFlow(MoveOutValue { value_ty, .. }), _) => Some(value_ty),
        (ValueFlow(MoveOutAndStoreValue { old_ty, .. }), _) => Some(old_ty),
        (_, CollectionSlotLifecycleSummaryDropProof::LoadedValueDrop(
            CollectionSlotDropObligation::DropLoadedValue { value_ty, .. },
        )) => Some(value_ty),
        _ => None,
    }
}

fn tracks_load(types: &TypeCtx, event: CollectionSlotLifecycleEvent) -> bool {
    let ty = match event {
        CollectionSlotLifecycleEvent::MoveOut { expected_ty }
        | CollectionSlotLifecycleEvent::DropInitialized { expected_ty } => expected_ty,
        CollectionSlotLifecycleEvent::ReplaceInitialized { old_ty, .. } => old_ty,
        _ => return false,
    };
    collection_slot_payload_type_needs_tracking(types, ty)
}

/// 直接の読み出しは Call と RawMemory の連続する二命令で表現される。
/// 呼び出し先で、引数から一度だけ読み、その結果を返すことを確認する。
/// 複数回の読み出しが一つの要約に集約されていても、個別の証明には使用しない。
fn paired_call<'a>(
    engine: &ResourceCheckEngine<'_>,
    ops: &'a [ResourceOp],
    index: usize,
) -> Option<&'a Place> {
    let call = ops.get(index.checked_sub(1)?)?;
    let load = &ops[index];
    if !unsafe_load_call_matches_raw_load(call, load) {
        return None;
    }
    let ResourceOp::Call {
        target: ResourceCallTarget::User { name, .. },
        output: call_output,
        args,
        span: call_span,
        ..
    } = call else { return None };
    let ResourceOp::RawMemory { span, .. } = load else { return None };
    if args.len() != 1 || span != call_span {
        return None;
    }
    let inputs = engine.raw_init_summaries.read_inputs(name)?;
    let function = inputs.function();
    let [param] = function.params.as_slice() else { return None };
    if param.mutable || !engine.types.same_type(param.ty, engine.types.i32()) {
        return None;
    }
    let [block] = function.blocks.as_slice() else { return None };
    let ResourceTerminator::Return { value: Some(result), .. } = &block.terminator
        else { return None };
    let mut found = false;
    for op in &block.ops {
        match op {
            ResourceOp::RawMemory { operation: RawMemoryOp::Load, output, args, .. }
                if !found && output == result && args.len() == 1
                    && inputs.operand(&args[0]) == Some(Operand::Parameter(0)) =>
            {
                found = true;
            }
            ResourceOp::Expr { .. } | ResourceOp::Read { .. } | ResourceOp::EndScope { .. }
            | ResourceOp::CallEffect { effect: EffectOp::UnsafeMemory { operation: RawMemoryOp::Load }, .. } => {}
            _ => return None,
        }
    }
    found.then_some(call_output)
}

/// 直線区間に実際の読み出しと要素の操作がある場合だけ、要素要約と同じ初期状態で検査する。
/// 外部の記憶領域を仮定するのはこの検査に限る。通常の raw 初期化表は変更しない。
/// 分岐や反復をまたぐ証明と、列挙子別の読み出し条件は独立の検査に残す。
pub(super) fn certified_slot_reads<'a>(
    engine: &ResourceCheckEngine<'_>,
    function: &ResourceFunction,
    ops: &'a [ResourceOp],
) -> Vec<CertifiedSlotRead<'a>> {
    let mut reads = Vec::new();
    if ops.iter().any(|op| matches!(op,
        ResourceOp::CollectionSlotDropTraversal { .. } | ResourceOp::CollectionSlotTransformRange { .. }
    )) {
        if let Some(witness) = certified_traversal_read(engine, function, ops) {
            reads.push(witness);
        }
    }
    let mut found_load = false;
    let mut end = 0;
    for (index, op) in ops.iter().enumerate() {
        match op {
            ResourceOp::Branch { .. } | ResourceOp::Match { .. } | ResourceOp::Loop { .. } => break,
            ResourceOp::RawMemory { operation: RawMemoryOp::Load, .. } => found_load = true,
            ResourceOp::CollectionSlotLifecycle { event, .. }
                if found_load && tracks_load(engine.types, *event) =>
            {
                end = index + 1;
            }
            _ => {}
        }
    }
    if end == 0 {
        return reads;
    }

    let types = engine.types;
    let mut probe = summary_check_engine(engine);
    let mut state = CollectionSlotSummaryBuildState::new(types, function);
    let mut pending = None;
    let mut events = Vec::new();
    for (index, op) in ops[..end].iter().enumerate() {
        match op {
            ResourceOp::RawMemory { operation: RawMemoryOp::Load, output, .. } => {
                // ここから生成される移転と破棄の根拠だけを使う。先行する別の load や
                // store を要素の置換の証明に流用しない。
                state.cells.raw_cell_value_flows = Default::default();
                pending = collection_slot_payload_type_needs_tracking(types, output.ty)
                    .then_some((index, output));
            }
            ResourceOp::CollectionSlotLifecycle { target, event, .. } => {
                if let Some((load, output)) = pending.take().filter(|_| tracks_load(types, *event)) {
                    collect_summary_event_op(
                        &mut events, &probe, &state, &function.params, target, *event,
                    );
                    if let Some(CollectionSlotLifecycleSummaryOp::Event { target, proof, .. }) =
                        events.pop()
                    {
                        if loaded_type(proof).is_some_and(|ty| types.same_type(ty, output.ty))
                            && types.same_type(target.ty, output.ty)
                        {
                            reads.push(CertifiedSlotRead {
                                output,
                                call_output: paired_call(engine, ops, load),
                                target,
                                traversal: false,
                            });
                        }
                    }
                }
            }
            ResourceOp::RawMemory { operation: RawMemoryOp::Store, .. } => {}
            ResourceOp::RawMemory { .. }
            | ResourceOp::CollectionStorageRelocate { .. }
            | ResourceOp::CollectionSlotDropTraversal { .. }
            | ResourceOp::CollectionSlotTransformRange { .. }
            | ResourceOp::IndirectCall { .. } => pending = None,
            _ => {}
        }
        apply_summary_leaf_state(&mut probe, &mut state, op);
        probe.auto_drop_points.clear();
    }
    reads
}

/// 一つの反復と一つの読み出しを持つ走査に限り、同じ反復から得た範囲証明を使う。
/// 破棄の走査は直線の本体、変換の走査は読み出し後に格納と破棄を選ぶ本体を対象とする。
fn certified_traversal_read<'a>(
    engine: &ResourceCheckEngine<'_>,
    function: &ResourceFunction,
    ops: &'a [ResourceOp],
) -> Option<CertifiedSlotRead<'a>> {
    let mut body = None;
    let mut traversal = None;
    for (index, op) in ops.iter().enumerate() {
        match op {
            ResourceOp::Loop { body_ops, .. } if body.is_none() => body = Some(body_ops.as_slice()),
            ResourceOp::CollectionSlotDropTraversal { expected_ty, .. }
            | ResourceOp::CollectionSlotTransformRange { expected_ty, .. } => {
                if !collection_slot_payload_type_needs_tracking(engine.types, *expected_ty) {
                    return None;
                }
                traversal = Some(index);
                break;
            }
            ResourceOp::Loop { .. } | ResourceOp::Match { .. } | ResourceOp::Branch { .. } => {
                return None;
            }
            _ => {}
        }
    }
    let body = body?;
    let traversal = traversal?;
    let marker = &ops[traversal];
    let transform = matches!(marker, ResourceOp::CollectionSlotTransformRange { .. });
    let mut load = None;
    let mut selected = false;
    for (index, op) in body.iter().enumerate() {
        match op {
            ResourceOp::RawMemory { operation: RawMemoryOp::Load, output, .. } if load.is_none() => {
                load = Some((index, output));
            }
            ResourceOp::Branch { then_ops, else_ops, .. }
                if transform && load.is_some() && !selected =>
            {
                for arm_op in then_ops.iter().chain(else_ops) {
                    match arm_op {
                        ResourceOp::RawMemory { operation: RawMemoryOp::Store, .. } => {}
                        ResourceOp::RawMemory { .. } | ResourceOp::Loop { .. }
                        | ResourceOp::Match { .. } | ResourceOp::Branch { .. } => return None,
                        _ => {}
                    }
                }
                selected = true;
            }
            ResourceOp::RawMemory { .. } | ResourceOp::Loop { .. }
            | ResourceOp::Match { .. } | ResourceOp::Branch { .. } => return None,
            _ => {}
        }
    }
    let (load, output) = load?;
    let mut summary = Vec::new();
    let mut probe = summary_check_engine(engine);
    let mut state = CollectionSlotSummaryBuildState::new(engine.types, function);
    collect_summary_ops_from_ops(
        &mut summary,
        &mut probe,
        &mut state,
        &function.params,
        engine.collection_slot_summaries,
        &ops[..=traversal],
    );
    let (storage, expected_ty, stride) = match summary.pop()? {
        CollectionSlotLifecycleSummaryOp::DropTraversal {
            storage,
            expected_ty,
            coverage: CollectionSlotLifecycleSummaryDropTraversalCoverage::ForallInitializedRange(range),
            ..
        } if !transform => {
            let CollectionSlotInitializedRangeDropTraversalProof::LoadedValueDrop(
                CollectionSlotDropObligation::DropLoadedValue { value_ty, .. },
            ) = range.drop_proof else { return None };
            if !engine.types.same_type(value_ty, output.ty) {
                return None;
            }
            (storage, expected_ty, range.element_stride)
        }
        CollectionSlotLifecycleSummaryOp::TransformRange {
            source_storage: storage, expected_ty, certificate, ..
        }
        | CollectionSlotLifecycleSummaryOp::TransformRangeSourceDrain {
            source_storage: storage, expected_ty, certificate, ..
        } if selected => {
            // 出力側の要素数が局所変数なら入力側の証明だけが要約に残る。
            // どちらも同じ入力を読み、同じ型の値を移動または破棄している。
            let ResourceOp::CollectionSlotTransformRange {
                source_storage, output_storage, expected_ty: ty, ..
            } = marker else { return None };
            if *ty != expected_ty
                || !engine.certifies_transform_read(source_storage, output_storage, expected_ty, certificate)
            {
                return None;
            }
            (storage, expected_ty, certificate.element_stride)
        }
        _ => return None,
    };
    if !engine.types.same_type(expected_ty, output.ty)
        || stride != crate::layout::storage_size_bytes(engine.types, output.ty)
    {
        return None;
    }
    Some(CertifiedSlotRead {
        output,
        call_output: paired_call(engine, body, load),
        target: storage,
        traversal: true,
    })
}

//! 所有領域を持つ集約値の再代入
//! 反復ごとに所有者が交替する場合、同じフィールド位置に新しい領域と
//! 使用量が入る。各経路の代入後に、その組に対して範囲を再検査する。

use crate::ast::Effect;
use crate::resource::model::EffectOp;
use super::{
    initialized, visit_ops, BorrowKind, I32ValueCondition, InitializedRawByteRange,
    InitializedRawRangeUnit, Place, PlaceProjection, PlaceRoot, ResourceCallTarget,
    ResourceCheckEngine, ResourceCheckState, ResourceOp, Vec,
};
use crate::resource::initialized_prefix_proof::{
    preserve_returned_ranges, range_is_in_output, scalar_callback,
};
use crate::resource::raw_pointer_type::type_can_carry_checked_pointer_input;

pub(super) fn candidates(
    engine: &ResourceCheckEngine<'_>,
    condition: &[ResourceOp],
    body: &[ResourceOp],
    paths: &[ResourceCheckState],
) -> Option<(Vec<Place>, Vec<InitializedRawByteRange>)> {
    let ranges = paths.iter().flat_map(|path| path.cells.initialized_raw_byte_ranges())
        .filter(|range| {
            range.unit == InitializedRawRangeUnit::Bytes
                && matches!(range.address.root, PlaceRoot::Local(_))
                && range.address.root == range.count.root
                && !range.count.projections.is_empty()
        });
    let mut out = Vec::new();
    let mut ranges = ranges.peekable();
    ranges.peek()?;
    let mut owners = Vec::new();
    let mut supported = true;
    let mut pending_callback = None;
    visit_ops(body, &mut |op| {
        // 間接呼び出しの effect と直後の呼び出し命令を同じ式として検査する。
        if let Some(origin) = pending_callback.take() {
            supported &= matches!(op, ResourceOp::IndirectCall { span, .. } if *span == origin)
                && scalar_callback(engine.types, op);
            return;
        }
        match op {
            ResourceOp::Assign { target, .. } => {
                if !target.projections.is_empty() || !matches!(target.root, PlaceRoot::Local(_)) {
                    supported = false;
                } else if !engine.types.is_copy(target.ty) && !owners.contains(target) {
                    owners.push(target.clone());
                }
            }
            ResourceOp::CallEffect { effect: EffectOp::IndirectCall { effect: Effect::Pure }, span } => {
                pending_callback = Some(*span);
            }
            ResourceOp::Call { effect, .. } | ResourceOp::CallEffect { effect, .. } => {
                supported &= effect.is_proof_pure();
            }
            ResourceOp::IndirectCall { .. }
            | ResourceOp::Loop { .. }
            | ResourceOp::Borrow { kind: BorrowKind::Unique, .. }
            | ResourceOp::RawMemory { .. } | ResourceOp::CollectionStorageRelocate { .. }
            | ResourceOp::CollectionSlotLifecycle { .. }
            | ResourceOp::CollectionSlotDropTraversal { .. }
            | ResourceOp::CollectionSlotTransformRange { .. } => supported = false,
            _ => {}
        }
    });
    supported &= pending_callback.is_none();
    if supported && !owners.is_empty() && read_only_condition(engine, condition) {
        for range in ranges {
            if owners.iter().any(|owner| range_is_in_output(engine.types, owner, range))
                && !out.contains(range)
            {
                out.push(range.clone());
            }
        }
    }
    (!out.is_empty()).then_some((owners, out))
}

/// 条件の評価で所有者や領域の内容が変化しない場合に限る。列挙値を
/// 受け取る述語には Copy の引数と、引数への書き込みがないことを要求する。
/// ポインタを含む引数では、要約が存在しないことを不変の根拠にしない。
fn read_only_condition(engine: &ResourceCheckEngine<'_>, ops: &[ResourceOp]) -> bool {
    ops.iter().all(|op| match op {
        ResourceOp::Read { source, .. } => engine.types.is_copy(source.ty),
        ResourceOp::Expr { .. } => true,
        ResourceOp::CallEffect { effect, .. } => effect.is_proof_pure(),
        ResourceOp::Call { output, target, args, effect, .. } => {
            effect.is_proof_pure() && (target.scalar().is_some() || matches!(
                target,
                ResourceCallTarget::User { name, .. }
                    if engine.types.resolve_id(output.ty) == engine.types.bool()
                        && args.iter().all(|arg| engine.types.is_copy(arg.ty)
                            && !type_can_carry_checked_pointer_input(engine.types, arg.ty))
                        && engine.raw_init_summaries.get(name).is_none_or(|summary| {
                            summary.param_release_requirements.is_empty()
                                && summary.param_cells.is_empty()
                                && summary.param_byte_ranges.is_empty()
                                && summary.variant_param_cells.is_empty()
                                && summary.variant_param_byte_ranges.is_empty()
                        })
            ))
        }
        _ => false,
    })
}

fn empty(
    engine: &ResourceCheckEngine<'_>,
    state: &ResourceCheckState,
    range: &InitializedRawByteRange,
) -> bool {
    state.raw_aliases.direct_i32_value(&range.count) == Some(0)
        && initialized(engine, state, &range.count)
        && initialized(engine, state, &range.address)
}

/// 入口の所有者は、使用量の下限とその使用量に対応する初期化
/// 範囲がともに成立している場合に限り、空でない状態から反復を始められる。
pub(super) fn initial_prefixes(
    engine: &ResourceCheckEngine<'_>,
    entry: &ResourceCheckState,
    mut ranges: Vec<InitializedRawByteRange>,
) -> Option<Vec<InitializedRawByteRange>> {
    ranges.retain(|range| {
        empty(engine, entry, range) || (entry.cells.initialized_raw_byte_ranges().contains(range)
            && initialized(engine, entry, &range.address)
            && initialized(engine, entry, &range.count)
            && entry.raw_aliases.i32_condition_is_known_true(
                &range.count, I32ValueCondition::NonNegative,
            ))
    });
    (!ranges.is_empty()).then_some(ranges)
}

/// 使用量を持つ列挙子に限ってその下限を要求する。追記に失敗して
/// 空の集約値を代入した経路は、使用量が 0 のときだけ範囲を持つ。
pub(super) fn join_paths(
    engine: &ResourceCheckEngine<'_>,
    paths: &mut [ResourceCheckState],
    facts: &[InitializedRawByteRange],
    owners: &[Place],
) {
    for owner in owners {
        if facts.iter().any(|range| range.count.root == owner.root
            && range.count.projections.iter().any(|p| matches!(p, PlaceProjection::EnumPayload { .. }))
        ) {
            preserve_returned_ranges(engine.types, owner, paths);
        }
    }
    for path in paths {
        for fact in facts {
            if empty(engine, path, fact) {
                path.cells.add_initialized_raw_byte_range(
                    &fact.address, &fact.count, fact.unit, fact.ty,
                );
            }
        }
    }
}

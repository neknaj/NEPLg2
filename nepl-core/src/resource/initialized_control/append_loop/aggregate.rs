//! 所有領域を持つ集約値の再代入
//! 反復ごとに所有者が交替する場合、同じフィールド位置に新しい領域と
//! 使用量が入る。各経路の代入後に、その組に対して範囲を再検査する。

use super::{
    initialized, visit_ops, BorrowKind, InitializedRawByteRange, InitializedRawRangeUnit,
    PlaceProjection, PlaceRoot, ResourceCallTarget, ResourceCheckEngine, ResourceCheckState,
    ResourceOp, Vec,
};
use crate::resource::initialized_prefix_proof::range_is_in_output;
use crate::resource::raw_pointer_type::type_can_carry_checked_pointer_input;

pub(super) fn candidates(
    engine: &ResourceCheckEngine<'_>,
    condition: &[ResourceOp],
    body: &[ResourceOp],
    paths: &[ResourceCheckState],
) -> Vec<InitializedRawByteRange> {
    let ranges = paths.iter().skip(1).flat_map(|path| path.cells.initialized_raw_byte_ranges())
        .filter(|range| {
            range.unit == InitializedRawRangeUnit::Bytes
                && matches!(range.address.root, PlaceRoot::Local(_))
                && range.address.root == range.count.root
                && !range.count.projections.is_empty()
                && range.count.projections.iter().all(|step| matches!(
                    step, PlaceProjection::Field { .. } | PlaceProjection::TupleField { .. }
                ))
        });
    let mut out = Vec::new();
    let mut ranges = ranges.peekable();
    if ranges.peek().is_none() {
        return out;
    }
    let mut owners = Vec::new();
    let mut supported = true;
    visit_ops(body, &mut |op| match op {
        ResourceOp::Assign { target, .. } => {
            if !target.projections.is_empty() || !matches!(target.root, PlaceRoot::Local(_)) {
                supported = false;
            } else if !engine.types.is_copy(target.ty) && !owners.contains(target) {
                owners.push(target.clone());
            }
        }
        ResourceOp::Call { effect, .. } | ResourceOp::CallEffect { effect, .. } => {
            supported &= effect.is_proof_pure();
        }
        ResourceOp::Loop { .. } | ResourceOp::IndirectCall { .. }
        | ResourceOp::Borrow { kind: BorrowKind::Unique, .. }
        | ResourceOp::RawMemory { .. } | ResourceOp::CollectionStorageRelocate { .. }
        | ResourceOp::CollectionSlotLifecycle { .. }
        | ResourceOp::CollectionSlotDropTraversal { .. }
        | ResourceOp::CollectionSlotTransformRange { .. } => supported = false,
        _ => {}
    });
    if supported && !owners.is_empty() && read_only_condition(engine, condition) {
        for range in ranges {
            if owners.iter().any(|owner| range_is_in_output(engine.types, owner, range))
                && !out.contains(range)
            {
                out.push(range.clone());
            }
        }
    }
    out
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

pub(super) fn empty_prefixes(
    engine: &ResourceCheckEngine<'_>,
    entry: &ResourceCheckState,
    mut ranges: Vec<InitializedRawByteRange>,
) -> Option<Vec<InitializedRawByteRange>> {
    ranges.retain(|range| empty(engine, entry, range));
    (!ranges.is_empty()).then_some(ranges)
}

/// 追記に失敗して空の集約値を代入した経路は、使用量が 0 のときだけ
/// 範囲を持つ。長さと組になる所有者の位置は成功時と同じである。
pub(super) fn record_empty_paths(
    engine: &ResourceCheckEngine<'_>,
    paths: &mut [ResourceCheckState],
    facts: &[InitializedRawByteRange],
) {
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

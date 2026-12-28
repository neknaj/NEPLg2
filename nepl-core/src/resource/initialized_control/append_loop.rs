//! 各反復で現在の所有者の先頭から使用済みの長さまでが初期化されていることを確認する。
//! 最初の反復から候補だけを採取し、長さの初期値を除いた状態で本体を再検査する。
use alloc::vec::Vec;

use crate::resource::cell_state_raw_range::{InitializedRawByteRange, InitializedRawRangeUnit};
use crate::resource::compiler_memory_place::region_token_raw_field_place;
use crate::resource::drop_point_path::ResourceDropPointPath;
use crate::resource::initialized::ResourceCheckEngine;
use crate::resource::initialized_path_state::{ResourceCheckState, ResourcePathAlternatives};
use crate::resource::initialized_path_state_merge::merge_resource_check_states;
use crate::resource::initialized_summary::RawCellReleaseRequirementKind;
use crate::resource::initialized_summary_byte_range_model::RawCellInitializationParamCount;
use crate::resource::initialized_summary_engine::summary_check_engine;
use crate::resource::model::{
    visit_ops, BorrowKind, CellState, I32ValueCondition, Place, PlaceProjection, PlaceRoot,
    ResourceBlockId, ResourceCallTarget, ResourceOffset, ResourceOp,
};
use crate::resource::place_utils::places_overlap;
use crate::resource_primitives::type_is_owner_token;

mod aggregate;

/// 検査の上限に達した場合は、通常の経路統合で得た保証だけを維持する。
const MAX_PROOF_PASSES: usize = 4;

pub(in crate::resource) fn certify(
    engine: &ResourceCheckEngine<'_>,
    condition: &[ResourceOp],
    body: &[ResourceOp],
    paths: &mut [ResourceCheckState],
    mut ranges: Vec<InitializedRawByteRange>,
    entry: impl FnOnce() -> ResourceCheckState,
) {
    // 先頭の状態は、一度も反復しない経路を表す。
    if let Some(body_paths) = paths.get(1..) {
        collect_candidates(&mut ranges, body_paths);
    }
    let owners = aggregate::candidates(engine, condition, body, paths);
    let whole_owner = !owners.is_empty();
    if !whole_owner && (ranges.is_empty() || !scalar_condition(condition)) {
        return;
    }
    let mut state = entry();
    let initial = if whole_owner {
        aggregate::empty_prefixes(engine, &state, owners)
    } else {
        initial_prefixes(engine, &state, body, ranges)
    };
    let Some(facts) = initial else {
        return;
    };
    for fact in &facts {
        // 初期値と、それを用いた整数の等式を反復中の上限にしない。
        state.raw_aliases.clear(&fact.count);
        state
            .variant_initializations
            .invalidate_range_inputs(&fact.count);
        state
            .cells
            .clear_initialized_raw_byte_ranges_through_value(&fact.count);
        if state.raw_aliases.i32_value(&fact.count).is_some() {
            return;
        }
        state
            .raw_aliases
            .add_i32_condition(&fact.count, I32ValueCondition::NonNegative);
    }
    state.cells.extend_initialized_raw_byte_ranges(facts.clone());
    if !preserved(engine, state, body, &facts, whole_owner) {
        return;
    }
    // 本体を一度も実行しない経路を含む。入口では空範囲である。
    for path in paths {
        for fact in &facts {
            path.raw_aliases.add_i32_condition(&fact.count, I32ValueCondition::NonNegative);
        }
        path.cells.extend_initialized_raw_byte_ranges(facts.clone());
    }
}

/// 一部の枝だけで書き込む場合は、合流前の記号変位から候補を得る。
/// ここでは書き込みの成立を仮定せず、反復末に検証する基底と長さを記録する。
pub(in crate::resource) fn collect_candidates(
    out: &mut Vec<InitializedRawByteRange>,
    paths: &[ResourceCheckState],
) {
    for state in paths {
        for range in state.cells.initialized_raw_byte_ranges() {
            if range.unit != InitializedRawRangeUnit::Bytes
                || !matches!(range.address.root, PlaceRoot::Local(_))
            {
                continue;
            }
            let Some((PlaceProjection::StorageOffset(ResourceOffset::Symbolic { place }), prefix)) =
                range.address.projections.split_last()
            else {
                continue;
            };
            if !prefix.iter().all(|step| {
                matches!(step, PlaceProjection::Field { .. } | PlaceProjection::TupleField { .. })
            }) {
                continue;
            }
            let mut candidate = range.clone();
            candidate.address.projections.pop();
            candidate.count = (**place).clone();
            if !out.contains(&candidate) {
                out.push(candidate);
            }
        }
    }
}

fn scalar_condition(ops: &[ResourceOp]) -> bool {
    ops.iter().all(|op| match op {
        ResourceOp::Read { .. } | ResourceOp::Expr { .. } => true,
        ResourceOp::CallEffect { effect, .. } => effect.is_proof_pure(),
        ResourceOp::Call { target, effect, .. } => {
            effect.is_proof_pure() && target.scalar().is_some()
        }
        _ => false,
    })
}

/// 追記先と初期値 0 の長さが同じループを追跡する。所有者の再代入時は、
/// 旧領域の範囲が失効する。代入後の所有者に対して各反復の保証を再確認する。
fn initial_prefixes(
    engine: &ResourceCheckEngine<'_>,
    entry: &ResourceCheckState,
    body: &[ResourceOp],
    ranges: Vec<InitializedRawByteRange>,
) -> Option<Vec<InitializedRawByteRange>> {
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    let mut scopes = Vec::new();
    let mut supported = true;
    let mut counted = false;
    visit_ops(body, &mut |op| match op {
        ResourceOp::Read { source, output, .. }
            if matches!(source.root, PlaceRoot::Local(_))
                && source.projections.is_empty()
                && engine.types.resolve_id(source.ty) == engine.types.i32() =>
        {
            reads.push((output.clone(), source.clone()));
        }
        ResourceOp::Assign { target, .. } => {
            writes.push(target.clone());
            if !target.projections.is_empty()
                || !(engine.types.is_copy(target.ty) || type_is_owner_token(engine.types, target.ty))
            {
                supported = false;
            }
        }
        ResourceOp::DeclareLocal { place, .. }
        | ResourceOp::Drop { place, .. }
        | ResourceOp::Move { source: place, .. } => scopes.push(place.clone()),
        ResourceOp::EndScope { locals, .. } => scopes.extend_from_slice(locals),
        ResourceOp::Match { arms, .. } => {
            scopes.extend(arms.iter().filter_map(|arm| arm.bind_local.clone()));
        }
        ResourceOp::Call {
            target: ResourceCallTarget::User { name, .. },
            effect,
            ..
        } => {
            let summary = engine.raw_init_summaries.get(name);
            let writes_range = summary.is_some_and(|summary| {
                summary.variant_param_byte_ranges.iter().any(|range| {
                    matches!(range.count, RawCellInitializationParamCount::VariantPayloadI32)
                })
            });
            let stores_cell = summary.is_some_and(|summary| {
                !summary.variant_param_cells.is_empty() || !summary.param_cells.is_empty()
            });
            let stores_only = summary.is_none_or(|summary| {
                summary.param_release_requirements.iter()
                    .all(|write| write.kind == RawCellReleaseRequirementKind::Store)
            });
            let writes = summary.is_some_and(|summary| !summary.param_release_requirements.is_empty());
            counted |= writes_range || stores_cell;
            supported &= stores_only && (writes_range || writes || effect.is_proof_pure());
        }
        ResourceOp::Loop { .. } | ResourceOp::IndirectCall { .. }
        | ResourceOp::Borrow { kind: BorrowKind::Unique, .. }
        | ResourceOp::RawMemory { .. } | ResourceOp::Call { .. }
        | ResourceOp::CollectionStorageRelocate { .. }
        | ResourceOp::CollectionSlotLifecycle { .. }
        | ResourceOp::CollectionSlotDropTraversal { .. }
        | ResourceOp::CollectionSlotTransformRange { .. } => supported = false,
        _ => {}
    });
    if !supported || !counted {
        return None;
    }
    let mut out = Vec::new();
    for mut range in ranges {
        let Some((_, count)) = reads.iter().find(|(value, _)| *value == range.count) else {
            continue;
        };
        if !writes.contains(count)
            || places_overlap(count, &range.address)
            || scopes.iter().any(|target| {
                places_overlap(target, count) || places_overlap(target, &range.address)
            })
            || writes.iter().any(|target| {
                if type_is_owner_token(engine.types, target.ty) {
                    region_token_raw_field_place(engine.types, target, engine.types.i32())
                        != range.address
                } else {
                    places_overlap(target, &range.address)
                }
            })
            || !engine.types.is_copy(range.ty)
            || entry.raw_aliases.i32_value(count) != Some(0)
            || !initialized(engine, entry, count)
            || !initialized(engine, entry, &range.address)
        {
            continue;
        }
        range.count = count.clone();
        if !out.contains(&range) {
            out.push(range);
        }
    }
    (!out.is_empty()).then_some(out)
}

fn initialized(engine: &ResourceCheckEngine<'_>, state: &ResourceCheckState, place: &Place) -> bool {
    matches!(state.cells.availability_state_with_types(engine.types, place), CellState::Initialized(_))
}

/// 反復末のすべての経路と入口の共通部分を求める。初期化以外の別名や
/// 判定条件も含めて状態が変化しなくなった場合にだけ候補を採用する。
fn preserved(
    engine: &ResourceCheckEngine<'_>,
    mut state: ResourceCheckState,
    body: &[ResourceOp],
    facts: &[InitializedRawByteRange],
    whole_owner: bool,
) -> bool {
    for _ in 0..MAX_PROOF_PASSES {
        let mut proof = summary_check_engine(engine);
        let mut path = state.clone();
        proof.check_ops(
            &mut path.cells,
            &mut path.collection_slots,
            &mut path.raw_aliases,
            &mut path.function_aliases,
            &mut path.pending_reallocs,
            &mut path.variant_initializations,
            body,
            ResourceDropPointPath { block: ResourceBlockId(usize::MAX), steps: Vec::new() },
        );
        if !proof.diagnostics.is_empty() {
            return false;
        }
        let mut ends = match proof.path_alternatives {
            ResourcePathAlternatives::Feasible(paths) => paths,
            ResourcePathAlternatives::None => alloc::vec![path],
        };
        if whole_owner {
            aggregate::record_empty_paths(engine, &mut ends, facts);
        }
        if ends.is_empty() || ends.iter().any(|end| !holds(engine, end, facts)) {
            return false;
        }
        ends.insert(0, state);
        let next = merge_resource_check_states(&ends);
        if next == ends[0] {
            return true;
        }
        if !holds(engine, &next, facts) {
            return false;
        }
        state = next;
    }
    false
}

fn holds(
    engine: &ResourceCheckEngine<'_>,
    state: &ResourceCheckState,
    facts: &[InitializedRawByteRange],
) -> bool {
    facts.iter().all(|fact| {
        initialized(engine, state, &fact.address)
            && initialized(engine, state, &fact.count)
            && state.cells.initialized_raw_byte_ranges().contains(fact)
            && state
                .raw_aliases
                .i32_condition_is_known_true(&fact.count, I32ValueCondition::NonNegative)
    })
}

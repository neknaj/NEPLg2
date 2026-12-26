use crate::types::TypeKind;

use super::collection_slot_summary_model::CollectionSlotLifecycleSummaryPlace;
use super::collection_slot_summary_target::summary_place_for_params_with_aliases;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{
    Place, PlaceRoot, ResourceConditionFact, ResourceI32RelationOp, ResourceLocal, ResourceOp,
};

/// `i < n` を含む条件のうち、初回の評価で `i == 0` と上限の不変性を証明できるものに限る。
/// この条件だけから `n` 個の要素が使用できるとは推論しない。
pub(super) fn loop_entry_bound(
    engine: &ResourceCheckEngine<'_>,
    raw_aliases: &RawCellAddressAliases,
    params: &[ResourceLocal],
    op: &ResourceOp,
) -> Option<CollectionSlotLifecycleSummaryPlace> {
    let ResourceOp::Loop {
        condition_ops,
        condition_fact,
        ..
    } = op
    else {
        return None;
    };
    let (index, bound) = initialized_range_loop_bound(raw_aliases, condition_fact.as_ref())?;
    let place = summary_place_for_params_with_aliases(params, raw_aliases, &bound)?;
    if raw_aliases.i32_value(&index) != Some(0)
        || !immutable_bound(engine, params, &place)
        || !condition_ops.iter().all(|op| match op {
            ResourceOp::Read { .. } | ResourceOp::Expr { .. } => true,
            ResourceOp::CallEffect { effect, .. } => effect.is_proof_pure(),
            ResourceOp::Call { effect, args, .. } => {
                effect.is_proof_pure()
                    && args.iter().all(|arg| {
                        matches!(
                            engine.types.get_ref(engine.types.resolve_id(arg.ty)),
                            TypeKind::I32 | TypeKind::Bool
                        )
                    })
            }
            _ => false,
        })
    {
        return None;
    }
    Some(place)
}

pub(super) fn immutable_bound(
    engine: &ResourceCheckEngine<'_>,
    params: &[ResourceLocal],
    bound: &CollectionSlotLifecycleSummaryPlace,
) -> bool {
    params.get(bound.parameter_index).is_some_and(|param| {
        !param.mutable
            && !matches!(
                engine.types.get_ref(engine.types.resolve_id(param.ty)),
                TypeKind::Reference(_, true)
            )
    })
}

pub(super) fn initialized_range_loop_bound(
    raw_aliases: &RawCellAddressAliases,
    fact: Option<&ResourceConditionFact>,
) -> Option<(Place, Place)> {
    let fact = fact?;
    let mut out = LoopBoundSearch::None;
    collect_initialized_range_loop_bound(raw_aliases, fact, &mut out);
    match out {
        LoopBoundSearch::One(bound) => Some(bound),
        LoopBoundSearch::None | LoopBoundSearch::Ambiguous => None,
    }
}

fn collect_initialized_range_loop_bound(
    raw_aliases: &RawCellAddressAliases,
    fact: &ResourceConditionFact,
    out: &mut LoopBoundSearch,
) {
    match fact {
        ResourceConditionFact::I32Relation { left, op, right } => match op {
            ResourceI32RelationOp::Lt => push_loop_bound(
                out,
                loop_counter_place(raw_aliases, left),
                raw_aliases.canonicalize_scalar(right),
            ),
            ResourceI32RelationOp::Gt => push_loop_bound(
                out,
                loop_counter_place(raw_aliases, right),
                raw_aliases.canonicalize_scalar(left),
            ),
            ResourceI32RelationOp::Eq
            | ResourceI32RelationOp::Ne
            | ResourceI32RelationOp::Le
            | ResourceI32RelationOp::Ge => {}
        },
        ResourceConditionFact::All(facts) => {
            for fact in facts {
                collect_initialized_range_loop_bound(raw_aliases, fact, out);
            }
        }
        ResourceConditionFact::Constant(_)
        | ResourceConditionFact::Unknown
        | ResourceConditionFact::Any(_)
        | ResourceConditionFact::EqZero { .. }
        | ResourceConditionFact::NeZero { .. }
        | ResourceConditionFact::Positive { .. }
        | ResourceConditionFact::NonPositive { .. }
        | ResourceConditionFact::Negative { .. }
        | ResourceConditionFact::NonNegative { .. } => {}
    }
}

enum LoopBoundSearch {
    None,
    One((Place, Place)),
    Ambiguous,
}

fn push_loop_bound(out: &mut LoopBoundSearch, index: Place, initialized_count: Place) {
    let candidate = (index, initialized_count);
    match out {
        LoopBoundSearch::None => *out = LoopBoundSearch::One(candidate),
        LoopBoundSearch::One(existing) if existing == &candidate => {}
        LoopBoundSearch::One(_) | LoopBoundSearch::Ambiguous => {
            *out = LoopBoundSearch::Ambiguous;
        }
    }
}

fn loop_counter_place(raw_aliases: &RawCellAddressAliases, place: &Place) -> Place {
    raw_aliases
        .scalar_aliases_for_value(place)
        .into_iter()
        .filter(loop_counter_candidate)
        .min_by_key(loop_counter_rank)
        .unwrap_or_else(|| place.clone())
}

fn loop_counter_candidate(place: &Place) -> bool {
    matches!(
        place.root,
        PlaceRoot::Local(_) | PlaceRoot::Return | PlaceRoot::Storage(_)
    )
}

fn loop_counter_rank(place: &Place) -> (u8, usize) {
    (
        match place.root {
            PlaceRoot::Local(_) => 0,
            PlaceRoot::Return => 1,
            PlaceRoot::Storage(_) => 2,
            PlaceRoot::Temporary(_) | PlaceRoot::I32Constant(_) | PlaceRoot::Unknown => 3,
        },
        place.projections.len(),
    )
}

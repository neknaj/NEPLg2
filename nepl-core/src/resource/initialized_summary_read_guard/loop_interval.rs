//! 反復のたびに検査する区間の証明。初回の変数値や整数の別名を使わず、
//! 減算を支配する条件とその枝で直接読み出した不変の束縛だけを使う。
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use super::ReadInputs;
use crate::resource::cell_state::CellTable;
use crate::resource::cell_state_raw_access::exact_address_suffix;
use crate::resource::cell_state_raw_range_model::InitializedRawRangeUnit;
use crate::resource::condition_fact::record_condition_fact_value_constraints;
use crate::resource::i32_extent_proof::scalar_place_covers_count;
use crate::resource::initialized_alias::RawCellAddressAliases;
use crate::resource::model::{
    visit_ops, BorrowKind, I32ValueCondition, Place, PlaceProjection, PlaceRoot,
    ResourceConditionFact, ResourceI32RelationOp, ResourceId, ResourceOffset, ResourceOp,
};
use crate::resource::scalar_primitive::I32ArithmeticPrimitive;
use crate::types::TypeId;

struct Interval {
    start: Place,
    upper_bounds: Vec<Place>,
}

#[derive(Default)]
pub(super) struct Intervals {
    writes: BTreeSet<PlaceRoot>,
    reads: BTreeMap<ResourceId, Place>,
    intervals: BTreeMap<ResourceId, Interval>,
}

impl Intervals {
    fn collect(inputs: &ReadInputs<'_>) -> Self {
        let mut out = Self::default();
        for param in &inputs.function().params {
            if param.mutable {
                out.writes.insert(param.place.root.clone());
            }
        }
        for block in &inputs.function().blocks {
            visit_ops(&block.ops, &mut |op| match op {
                ResourceOp::Read { source, output, .. } => {
                    if let PlaceRoot::Temporary(id) = output.root {
                        if output.projections.is_empty() {
                            out.reads.insert(id, source.clone());
                        }
                    }
                }
                ResourceOp::DeclareLocal {
                    place,
                    mutable: true,
                    ..
                }
                | ResourceOp::Assign { target: place, .. }
                | ResourceOp::Borrow {
                    source: place,
                    kind: BorrowKind::Unique,
                    ..
                } => {
                    out.writes.insert(place.root.clone());
                }
                _ => {}
            });
        }
        for block in &inputs.function().blocks {
            visit_ops(&block.ops, &mut |op| {
                if let ResourceOp::Branch {
                    condition_fact: Some(fact),
                    then_ops,
                    else_ops,
                    ..
                } = op
                {
                    out.collect_branch(inputs, fact, true, then_ops);
                    out.collect_branch(inputs, fact, false, else_ops);
                }
            });
        }
        out
    }

    /// 変位、減数、比較に現れる変数を同じ束縛に限定する。可変借用後の値や、
    /// 初回だけ同じ整数となる値には代入前の証明を適用しない。
    fn local<'a>(&'a self, value: &'a Place) -> Option<&'a Place> {
        if !value.projections.is_empty() {
            return None;
        }
        let source = match value.root {
            PlaceRoot::Temporary(id) => self.reads.get(&id)?,
            _ => value,
        };
        (matches!(source.root, PlaceRoot::Local(_))
            && source.projections.is_empty()
            && !self.writes.contains(&source.root))
        .then_some(source)
    }

    fn collect_branch(
        &mut self,
        inputs: &ReadInputs<'_>,
        fact: &ResourceConditionFact,
        truth: bool,
        ops: &[ResourceOp],
    ) {
        for op in ops {
            let ResourceOp::Call {
                output,
                target,
                args,
                ..
            } = op
            else {
                continue;
            };
            let PlaceRoot::Temporary(id) = output.root else {
                continue;
            };
            if !inputs.repeated(output)
                || I32ArithmeticPrimitive::from_resource_call_target(target)
                    != Some(I32ArithmeticPrimitive::Sub)
            {
                continue;
            }
            let [end, start] = args.as_slice() else {
                continue;
            };
            let (Some(start), Some(end)) = (self.local(start), self.local(end)) else {
                continue;
            };
            // 0 ≤ start ≤ end と、同じ分岐で必ず成立する end の上限だけを残す。
            let mut proof = RawCellAddressAliases::default();
            record_condition_fact_value_constraints(&mut proof, fact, truth);
            if !proof.i32_condition_is_known_true(start, I32ValueCondition::NonNegative)
                || !scalar_place_covers_count(&proof, end, start)
            {
                continue;
            }
            let mut upper_bounds = alloc::vec![end.clone()];
            for (op, limit) in proof
                .i32_relation_neighbors(end, &mut Default::default())
                .iter()
            {
                if matches!(
                    op,
                    ResourceI32RelationOp::Le
                        | ResourceI32RelationOp::Lt
                        | ResourceI32RelationOp::Eq
                ) && self.local(limit) == Some(limit)
                {
                    upper_bounds.push(limit.clone());
                }
            }
            self.intervals.insert(
                id,
                Interval {
                    start: start.clone(),
                    upper_bounds,
                },
            );
        }
    }
}

impl ReadInputs<'_> {
    pub(in crate::resource) fn loop_interval_is_initialized(
        &self,
        cells: &CellTable,
        aliases: &RawCellAddressAliases,
        address: &Place,
        count: &Place,
        ty: TypeId,
    ) -> bool {
        let PlaceRoot::Temporary(id) = count.root else {
            return false;
        };
        if !count.projections.is_empty()
            || !self.repeated(count)
            || cells.initialized_raw_byte_ranges().is_empty()
            || !matches!(
                address.projections.last(),
                Some(PlaceProjection::StorageOffset(
                    ResourceOffset::Symbolic { .. }
                ))
            )
        {
            return false;
        }
        let index = self.loop_intervals.get_or_init(|| Intervals::collect(self));
        let Some(interval) = index.intervals.get(&id) else {
            return false;
        };
        let stable = |p: &Place| {
            aliases
                .aliases_for(p)
                .iter()
                .all(|alias| !index.writes.contains(&alias.root))
        };
        if !stable(address) {
            return false;
        }
        cells.initialized_raw_byte_ranges().iter().any(|range| {
            if range.ty() != ty || range.unit() != InitializedRawRangeUnit::Bytes {
                return false;
            }
            let Some([PlaceProjection::StorageOffset(ResourceOffset::Symbolic { place })]) =
                exact_address_suffix(address, range.address())
            else {
                return false;
            };
            index.local(place) == Some(&interval.start)
                && index
                    .local(range.count())
                    .is_some_and(|n| interval.upper_bounds.contains(n))
                && stable(range.address())
        })
    }
}

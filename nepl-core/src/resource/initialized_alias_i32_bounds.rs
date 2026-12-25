extern crate alloc;

use alloc::vec::Vec;

use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_i32_condition_context::I32ConditionQueryContext;
use super::initialized_alias_relation_op::{relation_implication, relation_reverse};
use super::model::{I32ValueCondition, Place, ResourceI32RelationOp};

/// 現在の経路で取り得る符号付き整数の閉区間。演算の結果が i32 に収まるかを
/// 判定するため、直接の比較と既知の符号から上限と下限を求める。
#[derive(Clone, Copy)]
pub(super) struct I32Bounds {
    pub(super) min: i32,
    pub(super) max: i32,
}

impl I32Bounds {
    pub(super) fn scaled_fits(self, scale: usize) -> bool {
        let Ok(scale) = i32::try_from(scale) else {
            return false;
        };
        self.min.checked_mul(scale).is_some() && self.max.checked_mul(scale).is_some()
    }
}

impl RawCellAddressAliases {
    pub(super) fn i32_bounds_with_context(
        &self,
        place: &Place,
        context: &mut I32ConditionQueryContext,
    ) -> I32Bounds {
        use ResourceI32RelationOp::{Eq, Ge, Gt, Le, Lt, Ne};

        let mut bounds = self.direct_i32_bounds(place, context);
        if bounds.min == bounds.max || !self.i32_relations.has_facts() {
            return bounds;
        }
        // 比較相手からは定数と直接の符号条件だけを取得し、循環する比較を再帰しない。
        for (op, other) in self.i32_relation_neighbors(place, context).iter() {
            let rhs = self.direct_i32_bounds(other, context);
            match op {
                Ge => bounds.min = bounds.min.max(rhs.min),
                Gt => bounds.min = bounds.min.max(rhs.min.saturating_add(1)),
                Le => bounds.max = bounds.max.min(rhs.max),
                Lt => bounds.max = bounds.max.min(rhs.max.saturating_sub(1)),
                Eq => {
                    bounds.min = bounds.min.max(rhs.min);
                    bounds.max = bounds.max.min(rhs.max);
                }
                Ne => {}
            }
        }
        bounds
    }

    fn direct_i32_bounds(
        &self,
        place: &Place,
        context: &mut I32ConditionQueryContext,
    ) -> I32Bounds {
        use I32ValueCondition::{Negative, NonNegative, NonPositive, Positive};

        if let Some(value) = self.i32_value_with_context(place, context) {
            return I32Bounds {
                min: value,
                max: value,
            };
        }
        let aliases = self.scalar_aliases_for_value_with_context(place, context);
        let known = |condition| {
            self.i32_facts
                .condition_truth_for_aliases(&aliases, condition)
                == Some(true)
        };
        let min = if known(Positive) {
            1
        } else if known(NonNegative) {
            0
        } else {
            i32::MIN
        };
        let max = if known(Negative) {
            -1
        } else if known(NonPositive) {
            0
        } else {
            i32::MAX
        };
        I32Bounds { min, max }
    }
}

impl RawCellAddressAliases {
    pub(super) fn i32_strict_upper_bound_candidates(&self, place: &Place) -> Vec<Place> {
        let aliases = self.scalar_aliases_for(place);
        let mut out = Vec::new();
        for fact in self.i32_relations.relations_touching_aliases(&aliases) {
            if aliases.iter().any(|alias| alias == &fact.left)
                && relation_implication(fact.op, ResourceI32RelationOp::Lt) == Some(true)
            {
                push_unique_place(&mut out, self.canonicalize_scalar(&fact.right));
            } else if aliases.iter().any(|alias| alias == &fact.right)
                && relation_implication(relation_reverse(fact.op), ResourceI32RelationOp::Lt)
                    == Some(true)
            {
                push_unique_place(&mut out, self.canonicalize_scalar(&fact.left));
            }
        }
        out
    }
}

fn push_unique_place(out: &mut Vec<Place>, place: Place) {
    if !out.iter().any(|existing| existing == &place) {
        out.push(place);
    }
}

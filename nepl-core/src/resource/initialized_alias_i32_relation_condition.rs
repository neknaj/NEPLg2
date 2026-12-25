use alloc::vec::Vec;

use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_i32::condition_implication;
use super::initialized_alias_i32_condition_context::{
    I32ConditionQueryContext, I32RelationNeighbors,
};
use super::initialized_alias_relation_op::relation_reverse;
use super::model::{I32ValueCondition, Place, ResourceI32RelationOp};

impl RawCellAddressAliases {
    pub(super) fn i32_relation_condition_truth(
        &self,
        place: &Place,
        condition: I32ValueCondition,
        depth: usize,
        derive_false: bool,
        context: &mut I32ConditionQueryContext,
    ) -> Option<bool> {
        if !self.i32_relations.has_facts() {
            return None;
        }
        let relations = self.i32_relation_neighbors(place, context);
        for (relation, other) in relations.iter() {
            if self.relation_implies_condition(
                *relation,
                other,
                condition,
                depth,
                derive_false,
                context,
            ) == Some(true)
            {
                return Some(true);
            }
        }
        None
    }

    /// 同じ値について符号や零との関係を繰り返し調べるため、同一の検査状態に限って
    /// 比較相手を共有する。比較の向きをそろえ、別名に由来する同じ条件を一度だけ調べる。
    pub(super) fn i32_relation_neighbors(
        &self,
        place: &Place,
        context: &mut I32ConditionQueryContext,
    ) -> I32RelationNeighbors {
        if let Some(cached) = context.relations.get(place) {
            return cached.clone();
        }
        let aliases = self.scalar_aliases_for_value_with_context(place, context);
        let mut neighbors = Vec::new();
        let mut add = |op, other: &Place| {
            if !neighbors
                .iter()
                .any(|(known, target)| *known == op && target == other)
            {
                neighbors.push((op, other.clone()));
            }
        };
        for fact in &self.i32_relations.relations {
            if aliases.contains(&fact.left) {
                add(fact.op, &fact.right);
            }
            if aliases.contains(&fact.right) {
                add(relation_reverse(fact.op), &fact.left);
            }
        }
        let neighbors = I32RelationNeighbors::from(neighbors);
        context.relations.insert(place.clone(), neighbors.clone());
        neighbors
    }

    fn relation_implies_condition(
        &self,
        relation: ResourceI32RelationOp,
        other: &Place,
        condition: I32ValueCondition,
        depth: usize,
        derive_false: bool,
        context: &mut I32ConditionQueryContext,
    ) -> Option<bool> {
        use I32ValueCondition::{Negative, NonNegative, NonPositive, Positive};
        use ResourceI32RelationOp::{Eq, Ge, Gt, Le, Lt};

        if relation == Eq {
            return self.i32_condition_truth_inner(other, condition, depth, derive_false, context);
        }

        let required = match (relation, condition) {
            (Lt, Negative | NonPositive) => NonPositive,
            (Le, Negative) => Negative,
            (Le, NonPositive) => NonPositive,
            (Gt, Positive | NonNegative) => NonNegative,
            (Ge, Positive) => Positive,
            (Ge, NonNegative) => NonNegative,
            _ => return None,
        };
        if self.i32_condition_truth_inner(other, required, depth, derive_false, context)
            != Some(true)
        {
            return None;
        }
        if condition_implication(required, condition) == Some(false) {
            return None;
        }
        Some(true)
    }
}

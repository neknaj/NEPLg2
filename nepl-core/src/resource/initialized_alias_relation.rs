extern crate alloc;

use alloc::collections::BTreeSet;
use alloc::vec::Vec;

use super::initialized_alias_fact_product::FactProduct;
use super::initialized_alias_relation_op::{relation_implication, relation_reverse};
use super::model::{Place, ResourceI32RelationOp};
use super::place_utils::push_unique_place;

pub(super) type I32RelationFact = FactProduct<ResourceI32RelationOp, 2>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct I32RelationFacts {
    pub(super) relations: Vec<I32RelationFact>,
}

impl I32RelationFacts {
    pub(super) fn has_facts(&self) -> bool {
        !self.relations.is_empty()
    }

    pub(super) fn has_relation_touching_aliases(&self, aliases: &[Place]) -> bool {
        self.relations.iter().any(|fact| {
            fact.operands.iter().flatten().any(|place| aliases.contains(place))
        })
    }

    pub(super) fn condition_candidate_places(&self) -> Vec<Place> {
        let mut out = Vec::new();
        for fact in &self.relations {
            for place in fact.operands.iter().flatten() {
                push_unique_place(&mut out, place);
            }
        }
        out
    }

    pub(super) fn add_relation(
        &mut self,
        left: Vec<Place>,
        op: ResourceI32RelationOp,
        right: Vec<Place>,
    ) {
        I32RelationFact { op, operands: [left, right] }.record(&mut self.relations);
    }

    pub(super) fn for_each_neighbor(
        &self,
        aliases: &[Place],
        mut visit: impl FnMut(ResourceI32RelationOp, &Place),
    ) {
        for fact in &self.relations {
            let [left, right] = &fact.operands;
            if left.iter().any(|p| aliases.contains(p)) {
                for place in right {
                    visit(fact.op, place);
                }
            }
            if right.iter().any(|p| aliases.contains(p)) {
                for place in left {
                    visit(relation_reverse(fact.op), place);
                }
            }
        }
    }

    pub(super) fn relation_truth_for_aliases(
        &self,
        left_aliases: &[Place],
        op: ResourceI32RelationOp,
        right_aliases: &[Place],
    ) -> Option<bool> {
        relation_truth(
            self.relations.iter(),
            |p| left_aliases.contains(p),
            op,
            |p| right_aliases.contains(p),
        )
    }

    #[cfg(test)]
    pub(super) fn relation_truth_for_aliases_at_indices(
        &self,
        relation_indices: &[usize],
        left_aliases: &[Place],
        op: ResourceI32RelationOp,
        right_aliases: &[Place],
    ) -> Option<bool> {
        relation_truth(
            relation_indices.iter().filter_map(|&i| self.relations.get(i)),
            |p| left_aliases.contains(p),
            op,
            |p| right_aliases.contains(p),
        )
    }

    pub(super) fn relation_truth_for_alias_sets_at_indices(
        &self,
        relation_indices: &[usize],
        left_aliases: &BTreeSet<Place>,
        op: ResourceI32RelationOp,
        right_aliases: &BTreeSet<Place>,
    ) -> Option<bool> {
        relation_truth(
            relation_indices.iter().filter_map(|&i| self.relations.get(i)),
            |p| left_aliases.contains(p),
            op,
            |p| right_aliases.contains(p),
        )
    }

    pub(super) fn extend(&mut self, facts: Self) {
        for fact in facts.relations {
            fact.insert(&mut self.relations);
        }
    }
}

fn relation_truth<'a>(
    facts: impl Iterator<Item = &'a I32RelationFact>,
    is_left: impl Fn(&Place) -> bool,
    op: ResourceI32RelationOp,
    is_right: impl Fn(&Place) -> bool,
) -> Option<bool> {
    let mut truth = None;
    for fact in facts {
        let [left, right] = &fact.operands;
        let forward = left.iter().any(&is_left) && right.iter().any(&is_right);
        // 同じ組が両方向に該当すれば順方向を採る。別の組が逆方向にのみ
        // 該当するときは両方を照合し、矛盾から真偽を決めない。
        let reverse = left.iter().any(&is_right)
            && right.iter().any(&is_left)
            && (!forward
                || left.iter().any(|p| is_right(p) && !is_left(p))
                || right.iter().any(|p| is_left(p) && !is_right(p)));
        let directions = [
            forward.then_some(fact.op),
            reverse.then_some(relation_reverse(fact.op)),
        ];
        for direction in directions.into_iter().flatten() {
            let Some(implied) = relation_implication(direction, op) else {
                continue;
            };
            if truth.is_some_and(|known| known != implied) {
                return None;
            }
            truth = Some(implied);
        }
    }
    truth
}

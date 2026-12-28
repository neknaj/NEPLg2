extern crate alloc;

use alloc::vec::Vec;

use super::initialized_alias_fact_product::FactProduct;
use super::model::Place;

pub(super) type I32DifferenceFact = FactProduct<(), 3>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct I32DifferenceFacts {
    pub(super) facts: Vec<I32DifferenceFact>,
}

impl I32DifferenceFacts {
    pub(super) fn add_difference(
        &mut self,
        mut minuends: Vec<Place>,
        mut subtrahends: Vec<Place>,
        difference: &Place,
    ) {
        minuends.retain(|p| p != difference);
        subtrahends.retain(|p| p != difference);
        I32DifferenceFact {
            op: (),
            operands: [minuends, subtrahends, alloc::vec![difference.clone()]],
        }
        .record(&mut self.facts);
    }

    pub(super) fn results_for<'a>(
        &'a self,
        minuends: &'a [Place],
        subtrahends: &'a [Place],
    ) -> impl Iterator<Item = &'a Place> {
        self.facts.iter().filter_map(move |fact| {
            let [left, right, results] = &fact.operands;
            (left.iter().any(|p| minuends.contains(p))
                && right.iter().any(|p| subtrahends.contains(p)))
            .then_some(results)
        }).flatten()
    }

    pub(super) fn difference_sources_for_aliases(
        &self,
        difference_aliases: &[Place],
        canonicalize: impl Fn(&Place) -> Place,
    ) -> Vec<(Place, Place)> {
        let distinct = |places: &[Place]| {
            let mut out = Vec::new();
            for place in places {
                let value = canonicalize(place);
                if !out.contains(&value) {
                    out.push(value);
                }
            }
            out
        };
        let mut out = Vec::new();
        for fact in &self.facts {
            let [left, right, results] = &fact.operands;
            if !results.iter().any(|p| difference_aliases.contains(p)) {
                continue;
            }
            let right = distinct(right);
            for minuend in distinct(left) {
                for subtrahend in &right {
                    if !out.iter().any(|(a, b)| a == &minuend && b == subtrahend) {
                        out.push((minuend.clone(), subtrahend.clone()));
                    }
                }
            }
        }
        out
    }

    pub(super) fn extend(&mut self, facts: Self) {
        for fact in facts.facts {
            fact.insert(&mut self.facts);
        }
    }

    pub(super) fn push_difference_fact(&mut self, fact: I32DifferenceFact) {
        // ゼロの減算や代入で結果自身を含む組だけを除外する。
        // 別名の一つが入力にも現れる場合でも、独立した他の組は残る。
        let [left, right, results] = &fact.operands;
        if !results.iter().any(|p| left.contains(p) || right.contains(p)) {
            fact.insert(&mut self.facts);
            return;
        }
        for result in results {
            let without_result = |places: &[Place]| {
                places.iter().filter(|p| *p != result).cloned().collect()
            };
            I32DifferenceFact {
                op: (),
                operands: [without_result(left), without_result(right), alloc::vec![result.clone()]],
            }.insert(&mut self.facts);
        }
    }
}

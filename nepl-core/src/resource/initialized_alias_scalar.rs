extern crate alloc;

use alloc::vec::Vec;

use super::initialized_alias_i32::{condition_implication, I32ConditionFact, I32ValueFact};
use super::model::{I32ValueCondition, Place};
use super::place_utils::{place_suffix_after_prefix, push_unique_place, replace_place_prefix};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct I32AliasFacts {
    values: Vec<I32ValueFact>,
    conditions: Vec<I32ConditionFact>,
}

/// 同じ整数の別名に記録された条件を初出順に保持する。
/// 直接導かれる結果が矛盾する場合は、条件の組合せによる推論を行わない。
#[derive(Clone, Copy, Default)]
pub(super) struct I32KnownConditions([Option<I32ValueCondition>; 6]);

impl I32KnownConditions {
    pub(super) fn truth(&self, query: I32ValueCondition) -> Option<bool> {
        use I32ValueCondition::{EqZero, NeZero, Negative, NonNegative, NonPositive, Positive};

        let mut truth = None;
        for &known in self.0.iter().flatten() {
            let Some(implied) = condition_implication(known, query) else {
                continue;
            };
            if truth.is_some_and(|prior| prior != implied) {
                return None;
            }
            truth = Some(implied);
        }
        if truth.is_some() {
            return truth;
        }

        let has = |condition| self.0.contains(&Some(condition));
        let derived = if has(NonNegative) && has(NonPositive) {
            EqZero
        } else if has(NonNegative) && has(NeZero) {
            Positive
        } else if has(NonPositive) && has(NeZero) {
            Negative
        } else {
            return None;
        };
        condition_implication(derived, query)
    }
}

impl I32AliasFacts {
    pub(super) fn has_condition_sources(&self) -> bool {
        !self.values.is_empty() || !self.conditions.is_empty()
    }

    pub(super) fn has_condition_sources_for_aliases(&self, aliases: &[Place]) -> bool {
        aliases.iter().any(|alias| {
            self.values.iter().any(|fact| fact.place == *alias)
                || self.conditions.iter().any(|fact| fact.place == *alias)
        })
    }

    pub(super) fn constant_candidates(&self) -> impl Iterator<Item = &Place> {
        self.values.iter().map(|fact| &fact.place).chain(
            self.conditions.iter()
                .filter(|fact| fact.condition == I32ValueCondition::EqZero)
                .map(|fact| &fact.place)
        )
    }

    pub(super) fn condition_candidate_places(&self) -> Vec<Place> {
        let mut out = Vec::new();
        for fact in &self.values {
            push_unique_place(&mut out, &fact.place);
        }
        for fact in &self.conditions {
            push_unique_place(&mut out, &fact.place);
        }
        out
    }

    pub(super) fn set_value(&mut self, place: &Place, value: i32) {
        self.values.retain(|fact| fact.place != *place);
        self.conditions.retain(|fact| fact.place != *place);
        self.values.push(I32ValueFact {
            place: place.clone(),
            value,
        });
        for condition in conditions_implied_by_i32_value(value) {
            self.push_condition_fact(I32ConditionFact {
                place: place.clone(),
                condition: *condition,
            });
        }
    }

    pub(super) fn add_condition(&mut self, place: &Place, condition: I32ValueCondition) {
        self.push_condition_fact(I32ConditionFact {
            place: place.clone(),
            condition,
        });
    }

    pub(super) fn value_for_aliases(&self, aliases: &[Place]) -> Option<i32> {
        let mut value = None;
        for alias in aliases {
            for fact in &self.values {
                if fact.place != *alias {
                    continue;
                }
                match value {
                    Some(existing) if existing != fact.value => return None,
                    Some(_) => {}
                    None => value = Some(fact.value),
                }
            }
        }
        // 定数と比較した経路では値そのものがなくても 0 が確定する。
        // 非零である条件と矛盾したときは、値を補わない。
        value.or_else(|| {
            (self.known_conditions(aliases).truth(I32ValueCondition::EqZero) == Some(true))
                .then_some(0)
        })
    }

    pub(super) fn known_conditions(&self, aliases: &[Place]) -> I32KnownConditions {
        let mut known = I32KnownConditions::default();
        let mut count = 0;
        for alias in aliases {
            for fact in &self.conditions {
                if fact.place != *alias || known.0[..count].contains(&Some(fact.condition)) {
                    continue;
                }
                known.0[count] = Some(fact.condition);
                count += 1;
            }
        }
        known
    }

    pub(super) fn facts_with_replaced_prefix(&self, source: &Place, target: &Place) -> Self {
        let mut out = I32AliasFacts::default();
        for fact in &self.values {
            if let Some(place) = replace_place_prefix(&fact.place, source, target) {
                out.push_value_fact(I32ValueFact {
                    place,
                    value: fact.value,
                });
            }
        }
        for fact in &self.conditions {
            if let Some(place) = replace_place_prefix(&fact.place, source, target) {
                out.push_condition_fact(I32ConditionFact {
                    place,
                    condition: fact.condition,
                });
            }
        }
        out
    }

    pub(super) fn extend(&mut self, facts: I32AliasFacts) {
        for fact in facts.values {
            self.push_value_fact(fact);
        }
        for fact in facts.conditions {
            self.push_condition_fact(fact);
        }
    }

    pub(super) fn clear_prefix(&mut self, place: &Place) {
        self.values
            .retain(|fact| place_suffix_after_prefix(&fact.place, place).is_none());
        self.conditions
            .retain(|fact| place_suffix_after_prefix(&fact.place, place).is_none());
    }

    pub(super) fn merge_paths<'a>(
        paths: impl Iterator<Item = &'a Self> + Clone,
    ) -> Self {
        Self {
            values: super::initialized_alias::common_facts(paths.clone().map(|p| p.values.as_slice())),
            conditions: super::initialized_alias::common_facts(paths.map(|p| p.conditions.as_slice())),
        }
    }

    fn push_value_fact(&mut self, fact: I32ValueFact) {
        self.values.retain(|existing| existing.place != fact.place);
        self.values.push(fact);
    }

    fn push_condition_fact(&mut self, fact: I32ConditionFact) {
        if self.conditions.iter().any(|existing| existing == &fact) {
            return;
        }
        self.conditions.push(fact);
    }
}

fn conditions_implied_by_i32_value(value: i32) -> &'static [I32ValueCondition] {
    use I32ValueCondition::{EqZero, NeZero, Negative, NonNegative, NonPositive, Positive};
    if value == 0 {
        &[EqZero, NonNegative, NonPositive]
    } else if value > 0 {
        &[NeZero, Positive, NonNegative]
    } else {
        &[NeZero, Negative, NonPositive]
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::String;
    use crate::types::TypeCtx;
    use super::super::initialized_alias::RawCellAddressAliases;
    use super::super::initialized_alias_i32_condition_context::I32ConditionQueryContext;
    use super::*;
    use I32ValueCondition::{EqZero, Negative, NeZero, NonNegative, NonPositive, Positive};

    const CONDITIONS: [I32ValueCondition; 6] = [
        EqZero, NeZero, Positive, NonPositive, Negative, NonNegative,
    ];

    /// 各照会で別名と条件表を直接走査し、直接の含意を組合せより先に判定する。
    fn scan(
        facts: &I32AliasFacts,
        aliases: &[Place],
        query: I32ValueCondition,
    ) -> Option<bool> {
        let mut truth = None;
        for alias in aliases {
            for fact in &facts.conditions {
                if fact.place != *alias {
                    continue;
                }
                let Some(result) = condition_implication(fact.condition, query) else {
                    continue;
                };
                match truth {
                    Some(prior) if prior != result => return None,
                    Some(_) => {}
                    None => truth = Some(result),
                }
            }
        }
        if truth.is_some() {
            return truth;
        }
        let has = |condition| {
            aliases.iter().any(|alias| {
                facts.conditions.iter().any(|fact| fact.place == *alias && fact.condition == condition)
            })
        };
        if has(NonNegative) && has(NonPositive) {
            condition_implication(EqZero, query)
        } else if has(NonNegative) && has(NeZero) {
            condition_implication(Positive, query)
        } else if has(NonPositive) && has(NeZero) {
            condition_implication(Negative, query)
        } else {
            None
        }
    }

    #[test]
    fn known_conditions_match_direct_scan_for_all_subsets_and_queries() {
        let ty = TypeCtx::new().i32();
        let left = Place::local(String::from("left"), ty);
        let right = Place::local(String::from("right"), ty);
        let other = Place::local(String::from("other"), ty);
        for mask in 0..1usize << CONDITIONS.len() {
            let mut raw = RawCellAddressAliases::default();
            raw.copy_explicit_raw_address_alias(&left, &right);
            raw.i32_facts.add_condition(&other, Positive);
            for (index, condition) in CONDITIONS.into_iter().enumerate() {
                if mask & (1 << index) != 0 {
                    raw.i32_facts.add_condition([&left, &right][index % 2], condition);
                }
            }
            let mut aliases = raw.scalar_aliases_for_value(&left);
            assert!(aliases.contains(&left) && aliases.contains(&right) && !aliases.contains(&other));
            let mut context = I32ConditionQueryContext::default();
            for query in CONDITIONS {
                let expected = scan(&raw.i32_facts, &aliases, query);
                let known = raw.known_i32_conditions_with_context(&left, &mut context);
                assert_eq!(known.truth(query), expected, "mask={mask}, query={query:?}");
                aliases.reverse();
                assert_eq!(raw.i32_facts.known_conditions(&aliases).truth(query), expected);
            }
        }
    }

    #[test]
    fn direct_integer_precedes_conditions_and_conflicts_stay_local_to_a_path() {
        let ty = TypeCtx::new().i32();
        let left = Place::local(String::from("left"), ty);
        let right = Place::local(String::from("right"), ty);
        let mut raw = RawCellAddressAliases::default();
        raw.copy_explicit_raw_address_alias(&left, &right);
        raw.i32_facts.set_value(&left, 7);
        raw.i32_facts.add_condition(&right, Negative);
        let mut context = I32ConditionQueryContext::default();
        assert_eq!(raw.direct_i32_value_with_context(&left, &mut context), Some(7));
        assert_eq!(raw.i32_condition_truth_inner(&left, Negative, 0, false, &mut context), Some(false));
        raw.i32_facts.set_value(&right, -1);
        let mut next = I32ConditionQueryContext::default();
        assert_eq!(raw.direct_i32_value_with_context(&left, &mut next), None);
        assert_eq!(raw.known_i32_conditions_with_context(&left, &mut next).truth(Negative), None);
        assert_eq!(raw.direct_i32_value_with_context(&left, &mut next), None);
    }
}

use alloc::vec::Vec;

use crate::types::TypeCtx;

use super::condition_fact::simple_condition_value_constraint;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_i32_condition_context::I32ConditionQueryContext;
use super::model::{Place, ResourceConditionFact};
use super::owner_summary_i32_leaf::i32_leaf_places;
use super::owner_summary_variant_construct::ConstructedVariant;
use super::owner_summary_variant_i32_conditions::SUMMARY_I32_CONDITIONS;
use super::place_utils::place_with_suffix;
use super::summary::OwnerVariantPayloadCondition;
use super::variant_name::normalize_variant_name;

#[derive(Default)]
pub(super) struct OwnerVariantPayloadConditionAccumulator {
    conditions: Vec<OwnerVariantPayloadCondition>,
    seen_variants: Vec<alloc::string::String>,
    observations: usize,
    unknown_path_seen: bool,
}

impl OwnerVariantPayloadConditionAccumulator {
    pub(super) fn merge_path(
        &mut self,
        variant: alloc::string::String,
        path_conditions: Vec<OwnerVariantPayloadCondition>,
    ) {
        self.observations += 1;
        if self.unknown_path_seen {
            if !self.seen_variants.iter().any(|seen| seen == &variant) {
                self.seen_variants.push(variant);
            }
            return;
        }
        if self.seen_variants.iter().any(|seen| seen == &variant) {
            self.conditions.retain(|existing| {
                existing.variant != variant || path_conditions.contains(existing)
            });
            return;
        }
        self.seen_variants.push(variant);
        for condition in path_conditions {
            push_unique_variant_payload_condition(&mut self.conditions, condition);
        }
    }

    pub(super) fn observation_count(&self) -> usize {
        self.observations
    }

    pub(super) fn observe_unknown_path(&mut self) {
        self.observations += 1;
        self.unknown_path_seen = true;
        self.conditions.clear();
    }

    pub(super) fn into_conditions(self) -> Vec<OwnerVariantPayloadCondition> {
        self.conditions
    }

    #[cfg(test)]
    pub(super) fn conditions_snapshot(&self) -> Vec<OwnerVariantPayloadCondition> {
        self.conditions.clone()
    }
}

/// 列挙型の構築時に格納した入力と結果の payload は同じ型である。
/// 各 i32 フィールドの射影を一度だけ列挙し、同じ射影で格納前後を照合する。
pub(super) fn collect_owner_variant_payload_conditions(
    types: &TypeCtx,
    constructed_variant: &ConstructedVariant,
    value: &Place,
    branch_condition: Option<(&ResourceConditionFact, bool)>,
    raw_aliases: &RawCellAddressAliases,
) -> Vec<OwnerVariantPayloadCondition> {
    let mut conditions = SUMMARY_I32_CONDITIONS;
    // 分岐から得た条件を先頭とする要約の順序を保つ。
    if let Some((_, first)) =
        branch_condition.and_then(|(fact, truthy)| simple_condition_value_constraint(fact, truthy))
    {
        if let Some(index) = conditions.iter().position(|&c| c == first) {
            conditions[..=index].rotate_right(1);
        }
    }
    let mut groups = conditions.map(|_| Vec::new());
    for payload in &constructed_variant.payloads {
        let output = place_with_suffix(value, &payload.suffix, payload.input.ty);
        for leaf in i32_leaf_places(types, &payload.input) {
            let result = place_with_suffix(&output, &leaf.suffix, leaf.place.ty);
            let mut context = I32ConditionQueryContext::default();
            let input_possible = raw_aliases
                .can_prove_i32_value_condition_for_value_with_context(&leaf.place, &mut context);
            let output_possible = raw_aliases
                .can_prove_i32_value_condition_for_value_with_context(&result, &mut context);
            if !input_possible && !output_possible {
                continue;
            }
            for (&condition, group) in conditions.iter().zip(groups.iter_mut()) {
                if output_possible
                    && raw_aliases.i32_condition_is_known_true_with_context(
                        &result,
                        condition,
                        &mut context,
                    )
                    || input_possible
                        && raw_aliases.i32_condition_is_known_true_with_context(
                            &leaf.place,
                            condition,
                            &mut context,
                        )
                {
                    let mut suffix = payload.suffix.clone();
                    suffix.extend_from_slice(&leaf.suffix);
                    push_unique_variant_payload_condition(
                        group,
                        OwnerVariantPayloadCondition {
                            variant: normalize_variant_name(&constructed_variant.variant),
                            suffix,
                            ty: leaf.place.ty,
                            condition,
                        },
                    );
                }
            }
        }
    }
    groups.into_iter().flatten().collect()
}

fn push_unique_variant_payload_condition(
    out: &mut Vec<OwnerVariantPayloadCondition>,
    entry: OwnerVariantPayloadCondition,
) {
    if !out.iter().any(|existing| existing == &entry) {
        out.push(entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::model::{I32ValueCondition, PlaceProjection};
    use crate::types::TypeId;

    fn condition(variant: &str, condition: I32ValueCondition) -> OwnerVariantPayloadCondition {
        OwnerVariantPayloadCondition {
            variant: variant.into(),
            suffix: alloc::vec![PlaceProjection::EnumPayload {
                variant: variant.into(),
            }],
            ty: TypeId(1),
            condition,
        }
    }

    fn payload(name: &str) -> PlaceProjection {
        PlaceProjection::EnumPayload {
            variant: name.into(),
        }
    }

    #[test]
    fn nested_payload_facts_use_matching_input_and_output_paths_in_condition_order() {
        use crate::resource::owner_summary_variant_construct::ConstructedVariantPayload;
        use crate::types::{EnumVariantInfo, TypeKind};
        use alloc::{format, vec};
        use I32ValueCondition::*;

        let mut types = TypeCtx::new();
        let int = types.i32();
        let error = types.register_named(
            "Error".into(),
            TypeKind::Enum {
                name: "Error".into(),
                is_linear: false,
                type_params: vec![],
                variants: (0..512)
                    .map(|n| EnumVariantInfo {
                        name: format!("Code{n}"),
                        payload: Some(int),
                    })
                    .collect(),
            },
        );
        let result = types.register_named(
            "Result".into(),
            TypeKind::Enum {
                name: "Result".into(),
                is_linear: false,
                type_params: vec![],
                variants: vec![EnumVariantInfo {
                    name: "Err".into(),
                    payload: Some(error),
                }],
            },
        );
        let input = Place::local("error".into(), error);
        let output = Place::local("out".into(), result);
        let variant = ConstructedVariant {
            variant: "Err".into(),
            payloads: vec![ConstructedVariantPayload {
                input: input.clone(),
                suffix: vec![payload("Err")],
            }],
        };
        let first = place_with_suffix(&input, &[payload("Code0")], int);
        let last = place_with_suffix(&output, &[payload("Err"), payload("Code511")], int);
        let mut aliases = RawCellAddressAliases::default();
        aliases.set_i32_value(&first, 0);
        aliases.set_i32_value(&last, -1);
        let branch = ResourceConditionFact::NonNegative { place: last };
        let observed = collect_owner_variant_payload_conditions(
            &types,
            &variant,
            &output,
            Some((&branch, false)),
            &aliases,
        );
        let expected = [
            ("Code511", Negative),
            ("Code0", EqZero),
            ("Code511", NeZero),
            ("Code0", NonPositive),
            ("Code511", NonPositive),
            ("Code0", NonNegative),
        ]
        .into_iter()
        .map(|(name, condition)| OwnerVariantPayloadCondition {
            variant: "Err".into(),
            suffix: vec![payload("Err"), payload(name)],
            ty: int,
            condition,
        })
        .collect::<Vec<_>>();
        assert_eq!(observed, expected);
    }

    #[test]
    fn direct_payload_integer_literal_proves_conditions_without_alias_facts() {
        use crate::resource::model::PlaceRoot;
        use crate::resource::owner_summary_variant_construct::ConstructedVariantPayload;
        use crate::types::{EnumVariantInfo, TypeKind};
        use alloc::vec;
        let mut types = TypeCtx::new();
        let int = types.i32();
        let result = types.register_named(
            "Answer".into(),
            TypeKind::Enum {
                name: "Answer".into(),
                is_linear: false,
                type_params: vec![],
                variants: vec![EnumVariantInfo {
                    name: "Ok".into(),
                    payload: Some(int),
                }],
            },
        );
        let variant = ConstructedVariant {
            variant: "Ok".into(),
            payloads: vec![ConstructedVariantPayload {
                input: Place {
                    root: PlaceRoot::I32Constant(42),
                    projections: vec![],
                    ty: int,
                },
                suffix: vec![payload("Ok")],
            }],
        };
        let output = Place::local("return".into(), result);
        let facts = collect_owner_variant_payload_conditions(
            &types,
            &variant,
            &output,
            None,
            &RawCellAddressAliases::default(),
        );
        assert_eq!(
            facts.iter().map(|f| f.condition).collect::<Vec<_>>(),
            [
                I32ValueCondition::NeZero,
                I32ValueCondition::Positive,
                I32ValueCondition::NonNegative
            ]
        );
    }

    #[test]
    fn payload_condition_accumulator_intersects_same_variant_paths() {
        let mut accumulator = OwnerVariantPayloadConditionAccumulator::default();
        accumulator.merge_path(
            "Ok".into(),
            alloc::vec![
                condition("Ok", I32ValueCondition::EqZero),
                condition("Ok", I32ValueCondition::NonNegative),
                condition("Ok", I32ValueCondition::NonPositive),
            ],
        );
        accumulator.merge_path(
            "Ok".into(),
            alloc::vec![
                condition("Ok", I32ValueCondition::NeZero),
                condition("Ok", I32ValueCondition::NonNegative),
                condition("Ok", I32ValueCondition::Positive),
            ],
        );

        assert_eq!(
            accumulator.into_conditions(),
            alloc::vec![condition("Ok", I32ValueCondition::NonNegative)]
        );
    }

    #[test]
    fn payload_condition_accumulator_keeps_variants_independent_and_observes_empty_paths() {
        let mut accumulator = OwnerVariantPayloadConditionAccumulator::default();
        accumulator.merge_path(
            "Ok".into(),
            alloc::vec![condition("Ok", I32ValueCondition::EqZero)],
        );
        accumulator.merge_path(
            "Err".into(),
            alloc::vec![condition("Err", I32ValueCondition::Negative)],
        );
        accumulator.merge_path("Ok".into(), Vec::new());

        assert_eq!(
            accumulator.into_conditions(),
            alloc::vec![condition("Err", I32ValueCondition::Negative)]
        );
    }

    #[test]
    fn payload_condition_accumulator_clears_facts_across_unknown_paths_in_any_order() {
        for unknown_first in [false, true] {
            let mut accumulator = OwnerVariantPayloadConditionAccumulator::default();
            if unknown_first {
                accumulator.observe_unknown_path();
            }
            accumulator.merge_path(
                "Ok".into(),
                alloc::vec![condition("Ok", I32ValueCondition::EqZero)],
            );
            if !unknown_first {
                accumulator.observe_unknown_path();
            }
            assert!(accumulator.into_conditions().is_empty());
        }
    }
}

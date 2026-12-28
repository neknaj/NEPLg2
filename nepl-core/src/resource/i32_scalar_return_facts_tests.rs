use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;

use crate::types::{EnumVariantInfo, TypeCtx, TypeKind};

use super::super::initialized_alias::RawCellAddressAliases;
use super::super::initialized_alias_i32_condition_context::I32ConditionQueryContext;
use super::super::model::{I32ValueCondition, Place, ResourceI32RelationOp, ResourceLocal};
use super::super::owner_summary_i32_condition_leaf::I32LeafProjectionCache;
use super::*;

/// 同じ型の射影を再利用しても、値・別名・出力先の接頭辞は各呼び出しに固有である。
#[test]
fn slot_return_leaf_cache_does_not_reuse_values_across_paths() {
    let mut types = TypeCtx::new();
    let int = types.i32();
    let pair = types.tuple(vec![int, int]);
    let mut cache = I32LeafProjectionCache::default();
    for (name, value) in [("first", Some(7)), ("first", None), ("second", Some(11))] {
        let output = Place::local(String::from(name), pair);
        let leaves = cache.leaf_places_for_conditions(&types, &output);
        let mut aliases = RawCellAddressAliases::default();
        if let Some(value) = value {
            aliases.set_i32_value(&leaves[0].place, value);
            aliases.set_i32_value(&leaves[1].place, value);
        }
        let prefix = [PlaceProjection::EnumPayload { variant: String::from(name) }];
        let facts = collect_i32_scalar_return_facts_for_value_suffix_cached(
            &[], &types, &aliases, &output, &prefix, &mut cache, None,
        );
        let expected = collect_i32_scalar_return_facts_for_value_suffix_cached_with_projection_filter(
            &[],
            &types,
            &aliases,
            &output,
            &prefix,
            &mut I32LeafProjectionCache::default(),
            |_| true,
        );
        assert_eq!(facts, expected);
        if let Some(value) = value {
            assert_eq!(facts.constants.len(), 2);
            for fact in &facts.constants {
                assert_eq!(fact.value, value);
                assert!(fact.return_projection.starts_with(&prefix));
            }
        } else {
            assert!(facts.is_empty());
        }
    }
}

/// 相手側の射影数や由来の向きによらず、別名の直積から求めた候補と一致する。
#[test]
fn i32_return_candidates_preserve_alias_order_and_both_origin_directions() {
    let mut types = TypeCtx::new();
    let int = types.i32();
    let tuple = types.tuple(vec![int; 5]);
    let result = Place::local(String::from("result"), tuple);
    let unrelated = Place::local(String::from("other"), int);
    let param = ResourceLocal {
        name: String::from("input"),
        ty: tuple,
        mutable: false,
        place: Place::local(String::from("input"), tuple),
    };
    let mut cache = I32LeafProjectionCache::default();
    let returned = cache.leaf_places_for_conditions(&types, &result);
    let arguments = cache.leaf_places_for_conditions(&types, &param.place);
    let mut aliases = RawCellAddressAliases::default();
    let source = &arguments[0].place;
    aliases.copy_explicit_raw_address_alias(source, &arguments[1].place);
    aliases.copy_explicit_raw_address_alias(source, &returned[1].place);
    aliases.copy_explicit_raw_address_alias(source, &returned[0].place);
    aliases.record_scalar_projection(&returned[2].place, &arguments[2].place);
    aliases.record_scalar_projection(&arguments[3].place, &returned[3].place);
    aliases.record_scalar_projection(&returned[4].place, &unrelated);

    let pairs = aliases.projected_aliases_between(&result, &param.place);
    assert_eq!(pairs.len(), 4);
    let mut expected = Vec::new();
    for pair in pairs {
        push_unique_i32_scalar_projection(&mut expected, pair.left_projection);
    }
    expected.push(returned[2].suffix.clone());
    expected.push(returned[3].suffix.clone());
    let candidates = I32ScalarReturnCandidates::new(&[param], &aliases, &result);
    assert_eq!(candidates.parameters, expected);
    assert!(!candidates.parameters.contains(&returned[4].suffix));
    assert!(I32ScalarReturnCandidates::new(&[], &aliases, &result).parameters.is_empty());
}

/// 同じ経路が離れた位置に現れる場合も、従来の線形検索と同じ順に残す。
/// 根と型が異なる葉でも、経路が一致すれば出力する射影は一つである。
#[test]
fn distinct_i32_return_projections_preserve_first_occurrences() {
    let types = TypeCtx::new();
    let paths = [
        vec![PlaceProjection::TupleField { index: 2, offset_bytes: 8 }],
        vec![],
        vec![PlaceProjection::Field { index: 2, offset_bytes: 8 }],
        vec![PlaceProjection::Field { index: 2, offset_bytes: 4 }],
        vec![PlaceProjection::EnumPayload { variant: String::from("B") }],
        vec![PlaceProjection::EnumPayload { variant: String::from("A") }],
        vec![PlaceProjection::Deref, PlaceProjection::Deref],
        vec![PlaceProjection::Deref],
    ];
    let order = [0, 1, 2, 0, 3, 4, 1, 5, 5, 6, 7, 4];
    let leaves: Vec<_> = order
        .iter()
        .enumerate()
        .map(|(n, &idx)| OwnerLeafPlace {
            place: if n % 2 == 0 {
                Place::local(String::from("left"), types.i32())
            } else {
                Place::local(String::from("right"), types.u8())
            },
            suffix: paths[idx].clone(),
        })
        .collect();
    for prefix in [vec![], vec![PlaceProjection::Deref, PlaceProjection::Deref]] {
        let mut expected = Vec::new();
        for len in 0..=leaves.len() {
            if len > 0 {
                let mut projection = prefix.clone();
                projection.extend_from_slice(&leaves[len - 1].suffix);
                push_unique_i32_scalar_projection(&mut expected, projection);
            }
            assert_eq!(distinct_i32_return_projections(&leaves[..len], &prefix), expected);
        }
    }
}

/// 大規模な列挙型で、各バリアントの経路が二度ずつ現れる場合を検査する。
#[test]
fn distinct_i32_return_projections_keep_large_enum_declaration_order() {
    let types = TypeCtx::new();
    let place = Place::local(String::from("result"), types.i32());
    let paths: Vec<_> = (0..3066)
        .rev()
        .map(|i| vec![PlaceProjection::EnumPayload { variant: alloc::format!("Error{i}") }])
        .collect();
    let leaves: Vec<_> = paths
        .iter()
        .chain(paths.iter().rev())
        .map(|suffix| OwnerLeafPlace { place: place.clone(), suffix: suffix.clone() })
        .collect();
    assert_eq!(distinct_i32_return_projections(&leaves, &[]), paths);
}

/// 戻り値の中で同じ i32 値を表す複数の leaf がある場合、その等価性を
/// summary に保存して呼び出し元の戻り値にも復元できることを確認する。
///
/// Vec の len と initialized_len は別 field として戻るが、filter の成功経路では
/// どちらも同じ write index を表す。ここで relation を落とすと、後続の
/// initialized range cleanup が片方の count しか消せなくなる。
#[test]
fn i32_return_facts_preserve_equal_return_leaf_relations() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let pair_ty = types.tuple(vec![i32_ty, i32_ty]);
    let returned_value = Place::local(String::from("pair"), pair_ty);
    let mut leaf_cache = I32LeafProjectionCache::default();
    let leaves = leaf_cache.leaf_places_for_conditions(&types, &returned_value);
    let mut source_aliases = RawCellAddressAliases::default();

    source_aliases.add_i32_relation(
        &leaves[0].place,
        ResourceI32RelationOp::Eq,
        &leaves[1].place,
    );

    let facts = collect_i32_scalar_return_facts_for_value_suffix(
        &[],
        &types,
        &source_aliases,
        &returned_value,
        &[],
    );
    assert!(
        facts.relations.iter().any(|relation| {
            relation.left_return_projection == leaves[0].suffix
                && relation.op == ResourceI32RelationOp::Eq
                && relation.right_return_projection == leaves[1].suffix
        }),
        "戻り値 leaf 同士の等価 relation が summary に保存される必要がある"
    );

    let output = Place::local(String::from("out"), pair_ty);
    let mut applied_aliases = RawCellAddressAliases::default();
    assert!(apply_i32_scalar_return_facts(
        &mut applied_aliases,
        &output,
        &[],
        &facts,
        &types,
    ));
    let mut output_leaf_cache = I32LeafProjectionCache::default();
    let output_leaves = output_leaf_cache.leaf_places_for_conditions(&types, &output);
    assert_eq!(
        applied_aliases.i32_relation_truth(
            &output_leaves[0].place,
            ResourceI32RelationOp::Eq,
            &output_leaves[1].place,
        ),
        Some(true)
    );
}

/// return leaf の等価性は、直接 relation table に記録された Eq だけでなく、
/// offset graph から導出できる Eq でも summary に保存する。
///
/// collection summary では、同じ base counter から同じ offset で作った
/// len / initialized_len のような leaf が別 field として戻る。ここを直接
/// relation だけに狭めると、呼び出し元で range proof に必要な等価性が落ちる。
#[test]
fn i32_return_facts_preserve_offset_derived_equal_leaf_relations() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let pair_ty = types.tuple(vec![i32_ty, i32_ty]);
    let returned_value = Place::local(String::from("pair"), pair_ty);
    let mut leaf_cache = I32LeafProjectionCache::default();
    let leaves = leaf_cache.leaf_places_for_conditions(&types, &returned_value);
    let base = Place::local(String::from("base"), i32_ty);
    let mut source_aliases = RawCellAddressAliases::default();

    source_aliases.add_i32_offset(&base, &leaves[0].place, 1);
    source_aliases.add_i32_offset(&base, &leaves[1].place, 1);

    let facts = collect_i32_scalar_return_facts_for_value_suffix(
        &[],
        &types,
        &source_aliases,
        &returned_value,
        &[],
    );
    assert!(
        facts.relations.iter().any(|relation| {
            relation.left_return_projection == leaves[0].suffix
                && relation.op == ResourceI32RelationOp::Eq
                && relation.right_return_projection == leaves[1].suffix
        }),
        "offset graph から導出できる戻り値 leaf の等価 relation が summary に保存される必要がある"
    );
}

/// 多数の戻り値 leaf と relation fact が共存しても、全ての等価 relation を正確に保存する。
///
/// 32 leaf、3 leaf、2 leaf の各完全グループは合計500 relationを持つ。残る48 leafは
/// relationを持たないため、別グループとの偽の等価性を作ってはならない。
#[test]
fn i32_return_facts_preserve_large_relation_groups() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let aggregate_ty = types.tuple(vec![i32_ty; 85]);
    let returned_value = Place::local(String::from("aggregate"), aggregate_ty);
    let mut leaf_cache = I32LeafProjectionCache::default();
    let leaves = leaf_cache.leaf_places_for_conditions(&types, &returned_value);
    assert_eq!(leaves.len(), 85);
    let mut source_aliases = RawCellAddressAliases::default();

    for range in [0..32, 32..35, 35..37] {
        for left in range.clone() {
            for right in (left + 1)..range.end {
                source_aliases.add_i32_relation(
                    &leaves[left].place,
                    ResourceI32RelationOp::Eq,
                    &leaves[right].place,
                );
            }
        }
    }

    let mut condition_context = I32ConditionQueryContext::default();
    let leaf_indices: Vec<usize> = (0..leaves.len()).collect();
    let relation_index = I32ScalarReturnRelationIndex::new(&source_aliases);
    let candidates = I32ScalarReturnCandidates::new(&[], &source_aliases, &returned_value);
    let profiles = i32_scalar_return_relation_leaf_profiles(
        &source_aliases,
        &leaves,
        &leaf_indices,
        &relation_index,
        &candidates.condition_places,
        &mut condition_context,
    );
    assert_eq!(
        profiles.len(),
        85,
        "relation profileはleafごとに1件だけ作る"
    );
    assert!(profiles[..37].iter().all(|profile| profile.has_relation));
    assert!(profiles[37..].iter().all(|profile| !profile.has_relation));

    let facts = collect_i32_scalar_return_facts_for_value_suffix(
        &[],
        &types,
        &source_aliases,
        &returned_value,
        &[],
    );
    assert_eq!(facts.relations.len(), 500);
    assert!(facts.relations.iter().any(|relation| {
        relation.left_return_projection == leaves[0].suffix
            && relation.right_return_projection == leaves[31].suffix
    }));
    assert!(!facts.relations.iter().any(|relation| {
        relation.left_return_projection == leaves[31].suffix
            && relation.right_return_projection == leaves[32].suffix
    }));
}

#[test]
fn i32_relation_index_matches_full_scan_for_order_duplicates_and_conflicts() {
    let types = TypeCtx::new();
    let i32_ty = types.i32();
    let left = Place::local(String::from("left"), i32_ty);
    let right = Place::local(String::from("right"), i32_ty);
    let unrelated_left = Place::local(String::from("unrelated_left"), i32_ty);
    let unrelated_right = Place::local(String::from("unrelated_right"), i32_ty);
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_relation(&unrelated_left, ResourceI32RelationOp::Lt, &unrelated_right);
    aliases.add_i32_relation(&right, ResourceI32RelationOp::Eq, &left);
    aliases.add_i32_relation(&left, ResourceI32RelationOp::Ne, &right);

    let index = I32ScalarReturnRelationIndex::new(&aliases);
    let left_aliases = vec![left.clone(), left.clone()];
    let right_aliases = vec![right.clone(), right.clone()];
    let relation_indices = index.indices_for_aliases(&left_aliases);
    assert_eq!(relation_indices, vec![1, 2]);
    let left_alias_set = left_aliases.iter().cloned().collect();
    let right_alias_set = right_aliases.iter().cloned().collect();
    for op in [
        ResourceI32RelationOp::Lt,
        ResourceI32RelationOp::Le,
        ResourceI32RelationOp::Gt,
        ResourceI32RelationOp::Ge,
        ResourceI32RelationOp::Eq,
        ResourceI32RelationOp::Ne,
    ] {
        let authoritative =
            aliases
                .i32_relations
                .relation_truth_for_aliases(&left_aliases, op, &right_aliases);
        assert_eq!(
            authoritative,
            aliases.i32_relations.relation_truth_for_aliases_at_indices(
                &relation_indices,
                &left_aliases,
                op,
                &right_aliases,
            )
        );
        assert_eq!(
            authoritative,
            aliases
                .i32_relations
                .relation_truth_for_alias_sets_at_indices(
                    &relation_indices,
                    &left_alias_set,
                    op,
                    &right_alias_set,
                )
        );
    }
}

#[test]
fn i32_offset_reachable_index_preserves_all_relations_and_conflicts() {
    let types = TypeCtx::new();
    let i32_ty = types.i32();
    let shared = Place::local(String::from("shared"), i32_ty);
    let ignored = Place::local(String::from("ignored"), i32_ty);
    let left = I32ScalarReturnOffsetReachableIndex::new(vec![
        (shared.clone(), -2),
        (shared.clone(), i64::MIN),
        (ignored, i64::MIN),
    ]);
    let right = I32ScalarReturnOffsetReachableIndex::new(vec![(shared.clone(), -3)]);
    for (op, expected) in [
        (ResourceI32RelationOp::Eq, false),
        (ResourceI32RelationOp::Ne, true),
        (ResourceI32RelationOp::Lt, true),
        (ResourceI32RelationOp::Le, true),
        (ResourceI32RelationOp::Gt, false),
        (ResourceI32RelationOp::Ge, false),
    ] {
        assert_eq!(left.relation_truth(op, &right), Some(expected));
    }

    let conflicting =
        I32ScalarReturnOffsetReachableIndex::new(vec![(shared.clone(), -2), (shared.clone(), -3)]);
    assert_eq!(
        conflicting.relation_truth(ResourceI32RelationOp::Eq, &right),
        None
    );

    let minimum_only = I32ScalarReturnOffsetReachableIndex::new(vec![(shared.clone(), i64::MIN)]);
    let minimum_and_normal =
        I32ScalarReturnOffsetReachableIndex::new(vec![(shared.clone(), i64::MIN), (shared, -3)]);
    assert_eq!(
        minimum_only.relation_truth(ResourceI32RelationOp::Eq, &minimum_only),
        None
    );
    assert_eq!(
        minimum_only.relation_truth(ResourceI32RelationOp::Eq, &right),
        None
    );
    assert_eq!(
        minimum_and_normal.relation_truth(ResourceI32RelationOp::Eq, &right),
        Some(true)
    );
}

#[test]
fn i32_precomputed_return_relation_query_matches_authoritative_query() {
    let types = TypeCtx::new();
    let i32_ty = types.i32();
    let cases = [
        {
            let left = Place::local(String::from("value_left"), i32_ty);
            let right = Place::local(String::from("value_right"), i32_ty);
            let mut aliases = RawCellAddressAliases::default();
            aliases.set_i32_value(&left, 7);
            aliases.set_i32_value(&right, 7);
            (aliases, left, right)
        },
        {
            let left = Place::local(String::from("relation_left"), i32_ty);
            let right = Place::local(String::from("relation_right"), i32_ty);
            let mut aliases = RawCellAddressAliases::default();
            aliases.add_i32_relation(&left, ResourceI32RelationOp::Eq, &right);
            (aliases, left, right)
        },
        {
            let left = Place::i32_constant(0, i32_ty);
            let right = Place::local(String::from("zero_condition"), i32_ty);
            let mut aliases = RawCellAddressAliases::default();
            aliases.add_i32_condition(&right, I32ValueCondition::EqZero);
            (aliases, left, right)
        },
        {
            let base = Place::local(String::from("offset_base"), i32_ty);
            let left = Place::local(String::from("offset_left"), i32_ty);
            let right = Place::local(String::from("offset_right"), i32_ty);
            let mut aliases = RawCellAddressAliases::default();
            aliases.add_i32_offset(&base, &left, 1);
            aliases.add_i32_offset(&base, &right, 1);
            (aliases, left, right)
        },
        {
            let left = Place::local(String::from("unknown_left"), i32_ty);
            let right = Place::local(String::from("unknown_right"), i32_ty);
            (RawCellAddressAliases::default(), left, right)
        },
    ];

    for (aliases, left, right) in cases {
        let mut authoritative_context = I32ConditionQueryContext::default();
        let authoritative = aliases.i32_relation_truth_with_context(
            &left,
            ResourceI32RelationOp::Eq,
            &right,
            &mut authoritative_context,
        );
        let mut context = I32ConditionQueryContext::default();
        let left_value = aliases.i32_value_with_context(&left, &mut context);
        let right_value = aliases.i32_value_with_context(&right, &mut context);
        let left_direct_value = aliases.direct_i32_value_with_context(&left, &mut context);
        let right_direct_value = aliases.direct_i32_value_with_context(&right, &mut context);
        let left_zero_condition_truth = aliases.i32_condition_truth_inner(
            &left,
            I32ValueCondition::EqZero,
            0,
            true,
            &mut context,
        );
        let right_zero_condition_truth = aliases.i32_condition_truth_inner(
            &right,
            I32ValueCondition::EqZero,
            0,
            true,
            &mut context,
        );
        let left_aliases = aliases.scalar_aliases_for_value_with_context(&left, &mut context);
        let right_aliases = aliases.scalar_aliases_for_value_with_context(&right, &mut context);
        let explicit_relation_truth = aliases.i32_relations.relation_truth_for_aliases(
            &left_aliases,
            ResourceI32RelationOp::Eq,
            &right_aliases,
        );
        let left_reachable = I32ScalarReturnOffsetReachableIndex::new(
            aliases.i32_offset_reachable_from_with_context(&left, &mut context),
        );
        let right_reachable = I32ScalarReturnOffsetReachableIndex::new(
            aliases.i32_offset_reachable_from_with_context(&right, &mut context),
        );
        let offset_relation_truth =
            left_reachable.relation_truth(ResourceI32RelationOp::Eq, &right_reachable);
        assert_eq!(
            aliases.i32_relation_truth_with_precomputed_return_evidence(
                ResourceI32RelationOp::Eq,
                left_value,
                right_value,
                explicit_relation_truth,
                left_direct_value,
                right_direct_value,
                left_zero_condition_truth,
                right_zero_condition_truth,
                || offset_relation_truth,
            ),
            authoritative
        );
    }
}

/// 先に確定できる relation evidence がある場合、offset graph の比較を行わない。
///
/// return summary は多数の leaf pair を比較するため、authoritative query と同じ
/// evidence 順序を保ち、後段の探索を必要な場合だけ実行する。
#[test]
fn i32_precomputed_return_relation_query_defers_offset_fallback() {
    let aliases = RawCellAddressAliases::default();

    assert_eq!(
        aliases.i32_relation_truth_with_precomputed_return_evidence(
            ResourceI32RelationOp::Eq,
            Some(7),
            Some(7),
            None,
            Some(7),
            Some(7),
            Some(false),
            Some(false),
            || panic!("offset fallback must remain lazy after concrete values"),
        ),
        Some(true)
    );
    assert_eq!(
        aliases.i32_relation_truth_with_precomputed_return_evidence(
            ResourceI32RelationOp::Eq,
            None,
            None,
            Some(true),
            None,
            None,
            None,
            None,
            || panic!("offset fallback must remain lazy after an explicit relation"),
        ),
        Some(true)
    );

    assert_eq!(
        aliases.i32_relation_truth_with_precomputed_return_evidence(
            ResourceI32RelationOp::Eq,
            None,
            None,
            None,
            Some(0),
            None,
            None,
            Some(true),
            || panic!("offset fallback must remain lazy after a zero condition"),
        ),
        Some(true)
    );

    let mut offset_calls = 0;
    assert_eq!(
        aliases.i32_relation_truth_with_precomputed_return_evidence(
            ResourceI32RelationOp::Eq,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            || {
                offset_calls += 1;
                Some(false)
            },
        ),
        Some(false)
    );
    assert_eq!(offset_calls, 1);
}

/// 直接値0の戻り値 leaf と、relation chain を介して EqZero が証明される leaf の
/// 等価性を return summary に保存する。
///
/// relation candidate の絞り込みは条件 source へ接続された leaf を含める必要がある。
/// ここを直接条件だけに限定すると、実際の戻り値集約で必要な等価 relation が落ちる。
#[test]
fn i32_return_facts_preserve_zero_equality_through_relation_condition_chain() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let pair_ty = types.tuple(vec![i32_ty, i32_ty]);
    let returned_value = Place::local(String::from("pair"), pair_ty);
    let mut leaf_cache = I32LeafProjectionCache::default();
    let leaves = leaf_cache.leaf_places_for_conditions(&types, &returned_value);
    let condition_bridge = Place::local(String::from("condition_bridge"), i32_ty);
    let unrelated = Place::local(String::from("unrelated"), i32_ty);
    let mut source_aliases = RawCellAddressAliases::default();

    source_aliases.set_i32_value(&leaves[0].place, 0);
    source_aliases.add_i32_relation(&leaves[0].place, ResourceI32RelationOp::Ne, &unrelated);
    source_aliases.add_i32_relation(
        &leaves[1].place,
        ResourceI32RelationOp::Eq,
        &condition_bridge,
    );
    source_aliases.add_i32_condition(&condition_bridge, I32ValueCondition::EqZero);

    let facts = collect_i32_scalar_return_facts_for_value_suffix(
        &[],
        &types,
        &source_aliases,
        &returned_value,
        &[],
    );
    assert!(facts.relations.iter().any(|relation| {
        relation.left_return_projection == leaves[0].suffix
            && relation.op == ResourceI32RelationOp::Eq
            && relation.right_return_projection == leaves[1].suffix
    }));
}

/// 引数 leaf に対して既に成立している i32 condition は、呼び出し元へ戻す
/// parameter condition として保存する。
///
/// condition 探索には高速化のための前提判定があるため、直接条件が存在する
/// 経路で parameter condition を落とさないことを確認する。
#[test]
fn i32_return_facts_preserve_direct_parameter_conditions() {
    let types = TypeCtx::new();
    let i32_ty = types.i32();
    let param = ResourceLocal {
        name: String::from("value"),
        ty: i32_ty,
        mutable: false,
        place: Place::local(String::from("value"), i32_ty),
    };
    let returned_value = Place::local(String::from("out"), i32_ty);
    let mut source_aliases = RawCellAddressAliases::default();

    source_aliases.add_i32_condition(&param.place, I32ValueCondition::NonNegative);

    let facts = collect_i32_scalar_return_facts_for_value_suffix(
        &[param.clone()],
        &types,
        &source_aliases,
        &returned_value,
        &[],
    );

    assert!(
        facts.parameter_conditions.iter().any(|condition| {
            condition.parameter_index == 0
                && condition.parameter_projection.is_empty()
                && condition.condition == I32ValueCondition::NonNegative
        }),
        "直接記録された引数 condition は summary に保存される必要がある"
    );
}

/// parameter condition の最終結果が空に確定した後でも、戻り値 fact は収集を続ける。
///
/// i32 scalar return summary では parameter condition だけが全 return path の共通部分で
/// merge される。空の path を見た後の後続 path では parameter condition 探索を省けるが、
/// return constant / alias / offset は path ごとの戻り値 fact として必要であり、同時に
/// 落としてはならない。
#[test]
fn i32_return_facts_can_skip_parameter_conditions_without_dropping_return_facts() {
    let types = TypeCtx::new();
    let i32_ty = types.i32();
    let param = ResourceLocal {
        name: String::from("value"),
        ty: i32_ty,
        mutable: false,
        place: Place::local(String::from("value"), i32_ty),
    };
    let returned_value = Place::local(String::from("out"), i32_ty);
    let mut leaf_cache = I32LeafProjectionCache::default();
    let mut source_aliases = RawCellAddressAliases::default();

    source_aliases.add_i32_condition(&param.place, I32ValueCondition::NonNegative);
    source_aliases.set_i32_value(&returned_value, 7);

    let facts =
        collect_i32_scalar_return_facts_for_value_suffix_cached_without_parameter_conditions(
            &[param],
            &types,
            &source_aliases,
            &returned_value,
            &[],
            &mut leaf_cache,
            |_| true,
        );

    assert!(
        facts
            .constants
            .iter()
            .any(|constant| { constant.return_projection.is_empty() && constant.value == 7 }),
        "parameter condition を省略しても戻り値 constant fact は保持する必要がある"
    );
    assert!(
        facts.parameter_conditions.is_empty(),
        "空確定後の path では parameter condition を収集しない"
    );
}

/// scalar origin で戻り値が引数を指す場合、return alias fact として保存する。
///
/// return leaf の fact 収集は、巨大な戻り値型の全 leaf に対する alias graph 探索を
/// 避けるため、return prefix と parameter prefix を結ぶ候補だけを調べる。この経路で
/// copy によって作られた安定 origin の alias を落とさないことを確認する。
#[test]
fn i32_return_facts_preserve_scalar_origin_return_alias_to_parameter() {
    let types = TypeCtx::new();
    let i32_ty = types.i32();
    let param = ResourceLocal {
        name: String::from("value"),
        ty: i32_ty,
        mutable: false,
        place: Place::local(String::from("value"), i32_ty),
    };
    let returned_value = Place::local(String::from("out"), i32_ty);
    let mut source_aliases = RawCellAddressAliases::default();

    source_aliases.copy_scalar_facts_if_tracked(&param.place, &returned_value);

    let facts = collect_i32_scalar_return_facts_for_value_suffix(
        &[param.clone()],
        &types,
        &source_aliases,
        &returned_value,
        &[],
    );

    assert!(
        facts.aliases.iter().any(|alias| {
            alias.return_projection.is_empty()
                && alias.parameter_index == 0
                && alias.parameter_projection.is_empty()
        }),
        "scalar origin で引数を指す戻り値 alias は summary に保存される必要がある"
    );
}

/// plain alias は alias fact だけで復元できるため、offset 0 fact として重複保存しない。
///
/// offset fact は実際の offset graph を呼び出し境界へ運ぶためのものなので、単純な
/// scalar origin まで offset source 探索に入れると、大きな owner 戻り値で不要な
/// alias/origin 逆引きが増える。
#[test]
fn i32_return_facts_do_not_duplicate_plain_alias_as_zero_offset() {
    let types = TypeCtx::new();
    let i32_ty = types.i32();
    let param = ResourceLocal {
        name: String::from("value"),
        ty: i32_ty,
        mutable: false,
        place: Place::local(String::from("value"), i32_ty),
    };
    let returned_value = Place::local(String::from("out"), i32_ty);
    let mut source_aliases = RawCellAddressAliases::default();

    source_aliases.copy_scalar_facts_if_tracked(&param.place, &returned_value);

    let facts = collect_i32_scalar_return_facts_for_value_suffix(
        &[param.clone()],
        &types,
        &source_aliases,
        &returned_value,
        &[],
    );

    assert_eq!(
        facts.aliases.len(),
        1,
        "plain scalar origin は alias fact として保存する"
    );
    assert!(
        facts.offsets.is_empty(),
        "実 offset graph がない plain alias は offset 0 fact に重複保存しない"
    );
}

/// literal から offset graph で導ける引数 condition も、直接条件と同じく
/// parameter condition として保存する。
///
/// condition 探索の短絡は、i32 fact table が空でも offset が literal に到達する
/// ケースを安全側に残す必要がある。
#[test]
fn i32_return_facts_preserve_offset_constant_parameter_conditions() {
    let types = TypeCtx::new();
    let i32_ty = types.i32();
    let param = ResourceLocal {
        name: String::from("value"),
        ty: i32_ty,
        mutable: false,
        place: Place::local(String::from("value"), i32_ty),
    };
    let returned_value = Place::local(String::from("out"), i32_ty);
    let zero = Place::i32_constant(0, i32_ty);
    let mut source_aliases = RawCellAddressAliases::default();

    source_aliases.add_i32_offset(&zero, &param.place, 1);

    let facts = collect_i32_scalar_return_facts_for_value_suffix(
        &[param.clone()],
        &types,
        &source_aliases,
        &returned_value,
        &[],
    );

    assert!(
        facts.parameter_conditions.iter().any(|condition| {
            condition.parameter_index == 0
                && condition.parameter_projection.is_empty()
                && condition.condition == I32ValueCondition::Positive
        }),
        "literal 起点の offset から導ける引数 condition は summary に保存される必要がある"
    );
}

/// 引数に格納された積の符号は、乗算に必要な上限が判明した経路だけで要約に含める。
#[test]
fn i32_return_facts_preserve_scaled_parameter_conditions() {
    let types = TypeCtx::new();
    let i32_ty = types.i32();
    let param = ResourceLocal {
        name: String::from("value"),
        ty: i32_ty,
        mutable: false,
        place: Place::local(String::from("value"), i32_ty),
    };
    let returned_value = Place::local(String::from("out"), i32_ty);
    let source = Place::local(String::from("source"), i32_ty);
    let mut source_aliases = RawCellAddressAliases::default();

    source_aliases.add_i32_condition(&source, I32ValueCondition::NonNegative);
    source_aliases.add_i32_scale(&source, &param.place, 4);

    let unbounded = collect_i32_scalar_return_facts_for_value_suffix(
        core::slice::from_ref(&param),
        &types,
        &source_aliases,
        &returned_value,
        &[],
    );
    assert!(!unbounded.parameter_conditions.iter().any(|fact| {
        fact.parameter_index == 0 && fact.condition == I32ValueCondition::NonNegative
    }));
    source_aliases.add_i32_relation(
        &source,
        ResourceI32RelationOp::Le,
        &Place::i32_constant(i32::MAX / 4, i32_ty),
    );

    let facts = collect_i32_scalar_return_facts_for_value_suffix(
        &[param.clone()],
        &types,
        &source_aliases,
        &returned_value,
        &[],
    );

    assert!(
        facts.parameter_conditions.iter().any(|condition| {
            condition.parameter_index == 0
                && condition.parameter_projection.is_empty()
                && condition.condition == I32ValueCondition::NonNegative
        }),
        "乗算の上限と下限が既知の経路で、積の符号が要約に含まれていない"
    );
}

/// condition 探索の事前判定は、raw alias graph 全体ではなく対象 value に届く
/// scalar fact だけを見て true にする。
///
/// RPN の StringBuilder / ByteBuilder 系では、同じ関数内に無関係な i32 fact が
/// 多数存在する。ここを global な「何か証明できる」判定に戻すと、cold leaf ごとに
/// 全 condition を照会し直し、静的検査の固定費が増える。
#[test]
fn i32_condition_gate_ignores_unrelated_scalar_facts() {
    let types = TypeCtx::new();
    let i32_ty = types.i32();
    let cold = Place::local(String::from("cold"), i32_ty);
    let direct = Place::local(String::from("direct"), i32_ty);
    let offset = Place::local(String::from("offset"), i32_ty);
    let relation_left = Place::local(String::from("relation_left"), i32_ty);
    let relation_right = Place::local(String::from("relation_right"), i32_ty);
    let scale_source = Place::local(String::from("scale_source"), i32_ty);
    let scale_target = Place::local(String::from("scale_target"), i32_ty);
    let unrelated = Place::local(String::from("unrelated"), i32_ty);
    let mut aliases = RawCellAddressAliases::default();

    aliases.add_i32_condition(&unrelated, I32ValueCondition::NonNegative);
    assert!(
        !aliases.can_prove_i32_value_condition_for_value_with_context(
            &cold,
            &mut I32ConditionQueryContext::default()
        ),
        "無関係な i32 condition だけでは cold leaf の探索を開始しない"
    );

    aliases.add_i32_condition(&direct, I32ValueCondition::NonNegative);
    assert!(
        aliases.can_prove_i32_value_condition_for_value_with_context(
            &direct,
            &mut I32ConditionQueryContext::default()
        ),
        "対象 value 自身の direct condition は探索対象として扱う"
    );

    aliases.add_i32_offset(&Place::i32_constant(0, i32_ty), &offset, 1);
    assert!(
        aliases.can_prove_i32_value_condition_for_value_with_context(
            &offset,
            &mut I32ConditionQueryContext::default()
        ),
        "対象 value に届く offset fact は探索対象として扱う"
    );

    aliases.add_i32_relation(&relation_left, ResourceI32RelationOp::Eq, &relation_right);
    assert!(
        aliases.can_prove_i32_value_condition_for_value_with_context(
            &relation_left,
            &mut I32ConditionQueryContext::default()
        ),
        "対象 value に届く relation fact は探索対象として扱う"
    );

    aliases.add_i32_scale(&scale_source, &scale_target, 4);
    assert!(
        aliases.can_prove_i32_value_condition_for_value_with_context(
            &scale_target,
            &mut I32ConditionQueryContext::default()
        ),
        "対象 value に届く scale fact は探索対象として扱う"
    );
}

/// concrete variant などの上位解析で到達不能だと分かっている return leaf は、
/// fact 収集の前に除外できる。
///
/// Result の Ok / Err のような sibling variant payload を後から捨てるのではなく、
/// 不可能な projection への condition 探索を開始しないことを確認する。filter が
/// 不明な場合は caller が常に true を返すため、従来の保守的な全探索に戻る。
#[test]
fn i32_return_facts_projection_filter_skips_impossible_leaf() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let pair_ty = types.tuple(vec![i32_ty, i32_ty]);
    let returned_value = Place::local(String::from("pair"), pair_ty);
    let mut leaf_cache = I32LeafProjectionCache::default();
    let leaves = leaf_cache.leaf_places_for_conditions(&types, &returned_value);
    let mut source_aliases = RawCellAddressAliases::default();

    source_aliases.set_i32_value(&leaves[0].place, 10);
    source_aliases.set_i32_value(&leaves[1].place, 20);

    let facts = collect_i32_scalar_return_facts_for_value_suffix_cached_with_projection_filter(
        &[],
        &types,
        &source_aliases,
        &returned_value,
        &[],
        &mut leaf_cache,
        |projection| projection == leaves[0].suffix.as_slice(),
    );

    assert!(
        facts.constants.iter().any(|constant| {
            constant.return_projection == leaves[0].suffix && constant.value == 10
        }),
        "到達可能な leaf の constant fact は保持する必要がある"
    );
    assert!(
        !facts.constants.iter().any(|constant| {
            constant.return_projection == leaves[1].suffix && constant.value == 20
        }),
        "到達不能な leaf の constant fact は収集しない"
    );
}

/// sibling variant が不可能だと分かった時点で、その payload の子 leaf 列挙を始めない。
///
/// owner を含む Result では Err/Ok の片側だけで巨大な i32 leaf graph になるため、
/// leaf を全生成してから捨てると return fact 収集が path ごとに膨らむ。
#[test]
fn i32_return_facts_projection_filter_prunes_impossible_enum_payload_children() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let pair_ty = types.tuple(vec![i32_ty, i32_ty]);
    let result_ty = types.register_named(
        String::from("Result"),
        TypeKind::Enum {
            is_linear: false,
            name: String::from("Result"),
            type_params: Vec::new(),
            variants: vec![
                EnumVariantInfo {
                    name: String::from("Ok"),
                    payload: Some(pair_ty),
                },
                EnumVariantInfo {
                    name: String::from("Err"),
                    payload: Some(pair_ty),
                },
            ],
        },
    );
    let returned_value = Place::local(String::from("result"), result_ty);
    let mut leaf_cache = I32LeafProjectionCache::default();
    let leaves = leaf_cache.leaf_places_for_conditions(&types, &returned_value);
    let mut source_aliases = RawCellAddressAliases::default();
    let err_child_filter_calls = Cell::new(0);

    for (index, leaf) in leaves.iter().enumerate() {
        source_aliases.set_i32_value(&leaf.place, index as i32);
    }

    let facts = collect_i32_scalar_return_facts_for_value_suffix_cached_with_projection_filter(
        &[],
        &types,
        &source_aliases,
        &returned_value,
        &[],
        &mut leaf_cache,
        |projection| match projection.first() {
            Some(PlaceProjection::EnumPayload { variant }) if variant == "Ok" => true,
            Some(PlaceProjection::EnumPayload { variant }) if variant == "Err" => {
                if projection.len() > 1 {
                    err_child_filter_calls.set(err_child_filter_calls.get() + 1);
                }
                false
            }
            _ => true,
        },
    );

    assert_eq!(
        err_child_filter_calls.get(),
        0,
        "不可能な Err payload の子 leaf を filter へ渡す前に traversal を止める必要がある"
    );
    assert!(
        facts.constants.iter().any(|constant| {
            matches!(
                constant.return_projection.first(),
                Some(PlaceProjection::EnumPayload { variant }) if variant == "Ok"
            )
        }),
        "到達可能な Ok payload の fact は保持する必要がある"
    );
    assert!(
        !facts.constants.iter().any(|constant| {
            matches!(
                constant.return_projection.first(),
                Some(PlaceProjection::EnumPayload { variant }) if variant == "Err"
            )
        }),
        "到達不能な Err payload の fact は収集しない"
    );
}

/// filter が不明な場合は、到達不能かもしれない projection も保守的に残す。
///
/// concrete variant がまだ分からない時点で sibling payload を削ると、後続の path merge で
/// 別 path から戻る payload fact を失う。caller が常に true を返す fail-open 経路では、
/// 従来と同じ全 leaf 収集になることを固定する。
#[test]
fn i32_return_facts_projection_filter_fail_open_keeps_all_leaves() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let result_ty = result_i32_i32_type(&mut types, i32_ty);
    let returned_value = Place::local(String::from("result"), result_ty);
    let mut leaf_cache = I32LeafProjectionCache::default();
    let leaves = leaf_cache.leaf_places_for_conditions(&types, &returned_value);
    let mut source_aliases = RawCellAddressAliases::default();

    source_aliases.set_i32_value(&leaves[0].place, 10);
    source_aliases.set_i32_value(&leaves[1].place, 20);

    let facts = collect_i32_scalar_return_facts_for_value_suffix_cached_with_projection_filter(
        &[],
        &types,
        &source_aliases,
        &returned_value,
        &[],
        &mut leaf_cache,
        |_| true,
    );

    assert!(
        facts.constants.iter().any(|constant| {
            constant.return_projection == leaves[0].suffix && constant.value == 10
        }),
        "fail-open では先頭 variant payload の constant fact を保持する必要がある"
    );
    assert!(
        facts.constants.iter().any(|constant| {
            constant.return_projection == leaves[1].suffix && constant.value == 20
        }),
        "fail-open では sibling variant payload の constant fact も保持する必要がある"
    );
}

/// return leaf の filter は、戻り値 leaf の探索だけを狭め、引数 condition は落とさない。
///
/// 引数 condition は呼び出し元の事前条件として扱う fact であり、戻り値の concrete variant
/// payload が片側だけ可能な場合でも、関数本体で要求される parameter condition は
/// summary に残す必要がある。
#[test]
fn i32_return_facts_projection_filter_preserves_parameter_conditions() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let result_ty = result_i32_i32_type(&mut types, i32_ty);
    let returned_value = Place::local(String::from("result"), result_ty);
    let param = ResourceLocal {
        name: String::from("value"),
        ty: i32_ty,
        mutable: false,
        place: Place::local(String::from("value"), i32_ty),
    };
    let mut leaf_cache = I32LeafProjectionCache::default();
    let leaves = leaf_cache.leaf_places_for_conditions(&types, &returned_value);
    let mut source_aliases = RawCellAddressAliases::default();

    source_aliases.add_i32_condition(&param.place, I32ValueCondition::NonNegative);
    source_aliases.set_i32_value(&leaves[0].place, 10);
    source_aliases.set_i32_value(&leaves[1].place, 20);

    let facts = collect_i32_scalar_return_facts_for_value_suffix_cached_with_projection_filter(
        &[param.clone()],
        &types,
        &source_aliases,
        &returned_value,
        &[],
        &mut leaf_cache,
        |projection| projection == leaves[0].suffix.as_slice(),
    );

    let hidden = collect_i32_scalar_return_facts_for_value_suffix_cached_with_projection_filter(
        &[param],
        &types,
        &source_aliases,
        &returned_value,
        &[],
        &mut leaf_cache,
        |_| false,
    );
    assert!(hidden.constants.is_empty());
    assert!(hidden.relations.is_empty());
    assert_eq!(hidden.parameter_conditions, facts.parameter_conditions);
    assert!(
        !facts.constants.iter().any(|constant| {
            constant.return_projection == leaves[1].suffix && constant.value == 20
        }),
        "到達不能な sibling payload の戻り値 fact は収集しない"
    );
    assert!(
        facts.parameter_conditions.iter().any(|condition| {
            condition.parameter_index == 0
                && condition.parameter_projection.is_empty()
                && condition.condition == I32ValueCondition::NonNegative
        }),
        "戻り値 projection filter は引数 condition を削ってはならない"
    );
}

/// 到達可能な leaf の offset 由来 relation は保持し、到達不能 sibling leaf だけを落とす。
///
/// collection summary では offset graph から戻り値 leaf の等価性を復元するため、
/// filter は「到達不能 leaf を候補に入れない」だけに留め、到達可能 leaf 同士の
/// relation proof を壊してはならない。
#[test]
fn i32_return_facts_projection_filter_keeps_possible_offset_relation() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let ok_pair_ty = types.tuple(vec![i32_ty, i32_ty]);
    let result_ty = types.register_named(
        String::from("Result"),
        TypeKind::Enum {
            is_linear: false,
            name: String::from("Result"),
            type_params: Vec::new(),
            variants: vec![
                EnumVariantInfo {
                    name: String::from("Ok"),
                    payload: Some(ok_pair_ty),
                },
                EnumVariantInfo {
                    name: String::from("Err"),
                    payload: Some(i32_ty),
                },
            ],
        },
    );
    let returned_value = Place::local(String::from("result"), result_ty);
    let mut leaf_cache = I32LeafProjectionCache::default();
    let leaves = leaf_cache.leaf_places_for_conditions(&types, &returned_value);
    let base = Place::local(String::from("base"), i32_ty);
    let mut source_aliases = RawCellAddressAliases::default();
    let ok_first = leaves
        .iter()
        .find(|leaf| {
            matches!(
                leaf.suffix.first(),
                Some(PlaceProjection::EnumPayload { variant }) if variant == "Ok"
            ) && matches!(
                leaf.suffix.get(1),
                Some(PlaceProjection::TupleField { index: 0, .. })
            )
        })
        .expect("Ok first tuple leaf must exist");
    let ok_second = leaves
        .iter()
        .find(|leaf| {
            matches!(
                leaf.suffix.first(),
                Some(PlaceProjection::EnumPayload { variant }) if variant == "Ok"
            ) && matches!(
                leaf.suffix.get(1),
                Some(PlaceProjection::TupleField { index: 1, .. })
            )
        })
        .expect("Ok second tuple leaf must exist");
    let err_leaf = leaves
        .iter()
        .find(|leaf| {
            matches!(
                leaf.suffix.first(),
                Some(PlaceProjection::EnumPayload { variant }) if variant == "Err"
            )
        })
        .expect("Err payload leaf must exist");

    source_aliases.add_i32_offset(&base, &ok_first.place, 1);
    source_aliases.add_i32_offset(&base, &ok_second.place, 1);
    source_aliases.add_i32_offset(&base, &err_leaf.place, 1);

    let facts = collect_i32_scalar_return_facts_for_value_suffix_cached_with_projection_filter(
        &[],
        &types,
        &source_aliases,
        &returned_value,
        &[],
        &mut leaf_cache,
        |projection| {
            matches!(
                projection.first(),
                Some(PlaceProjection::EnumPayload { variant }) if variant == "Ok"
            )
        },
    );

    assert!(
        facts.relations.iter().any(|relation| {
            relation.left_return_projection == ok_first.suffix
                && relation.op == ResourceI32RelationOp::Eq
                && relation.right_return_projection == ok_second.suffix
        }),
        "到達可能な Ok payload leaf 同士の offset 由来 Eq relation は保持する必要がある"
    );
    assert!(
        !facts.relations.iter().any(|relation| {
            relation.left_return_projection == err_leaf.suffix
                || relation.right_return_projection == err_leaf.suffix
        }),
        "到達不能な Err payload leaf を含む relation は収集しない"
    );
}

#[test]
fn variant_specific_return_conditions_cannot_constrain_the_input_or_another_variant() {
    let mut types = TypeCtx::new();
    let scalar_ty = types.i32();
    let result_ty = result_i32_i32_type(&mut types, scalar_ty);
    let arg = Place::local("x".into(), scalar_ty);
    let result = Place::temporary(crate::resource::model::ResourceId(0), result_ty);
    let ok = PlaceProjection::EnumPayload { variant: "Ok".into() };
    let err = PlaceProjection::EnumPayload { variant: "Err".into() };
    let projection = |tag: &PlaceProjection| result.clone().with_projection(tag.clone(), scalar_ty);
    let alias = |tag: &PlaceProjection| I32ScalarReturnAlias {
        return_projection: vec![tag.clone()],
        parameter_index: 0,
        parameter_projection: Vec::new(),
        scalar_ty,
    };
    // 入力が 0 なら Ok x、それ以外は Err x を返す。どちらも x を格納するが、
    // 呼び出しただけでは x の値を一つに決定できない。
    let facts = I32ScalarReturnFacts {
        aliases: vec![alias(&ok), alias(&err)],
        constants: vec![I32ScalarReturnConstant {
            return_projection: vec![ok.clone()],
            scalar_ty,
            value: 0,
        }],
        return_conditions: vec![I32ScalarReturnCondition {
            return_projection: vec![err.clone()],
            scalar_ty,
            condition: I32ValueCondition::NeZero,
        }],
        ..Default::default()
    };
    let mut aliases = RawCellAddressAliases::default();
    assert!(apply_i32_scalar_return_facts(
        &mut aliases, &result, core::slice::from_ref(&arg), &facts, &types,
    ));
    assert_eq!(aliases.i32_value(&arg), None);
    assert_eq!(aliases.i32_value(&projection(&ok)), Some(0));
    assert_eq!(aliases.i32_value(&projection(&err)), None);
    assert!(aliases.i32_condition_is_known_true(&projection(&err), I32ValueCondition::NeZero));
    assert!(!aliases.i32_condition_is_known_true(&arg, I32ValueCondition::NeZero));

    for (tag, expected) in [("Ok", Some(0)), ("Err", None)] {
        let mut path = RawCellAddressAliases::default();
        assert!(apply_i32_scalar_return_facts_on_path(
            &mut path, &result, core::slice::from_ref(&arg), &facts, &types, Some(tag),
        ));
        assert_eq!(path.i32_value(&arg), expected);
        assert_eq!(path.i32_condition_is_known_true(&arg, I32ValueCondition::NeZero), tag == "Err");
    }
}

#[test]
fn a_selected_variant_retains_the_known_length_offset_only_in_its_own_scope() {
    let mut types = TypeCtx::new();
    let scalar_ty = types.i32();
    let result_ty = result_i32_i32_type(&mut types, scalar_ty);
    let arg = Place::local("before".into(), scalar_ty);
    let result = Place::local("out".into(), result_ty);
    let ok = PlaceProjection::EnumPayload { variant: "Ok".into() };
    let after = result.clone().with_projection(ok.clone(), scalar_ty);
    let facts = I32ScalarReturnFacts {
        offsets: vec![I32ScalarReturnOffset {
            return_projection: vec![ok.clone()],
            parameter_index: 0,
            parameter_projection: Vec::new(),
            scalar_ty,
            offset: 1,
        }],
        return_conditions: vec![I32ScalarReturnCondition {
            return_projection: vec![ok.clone()],
            scalar_ty,
            condition: I32ValueCondition::NonNegative,
        }],
        ..Default::default()
    };
    for (selected, expected) in [(None, false), (Some("Ok"), true), (Some("Err"), false)] {
        let mut path = RawCellAddressAliases::default();
        apply_i32_scalar_return_facts_on_path(
            &mut path, &result, core::slice::from_ref(&arg), &facts, &types, selected,
        );
        assert_eq!(path.i32_offsets.has_offset_for_aliases(core::slice::from_ref(&after)), expected);
        assert_eq!(
            path.i32_condition_is_known_true(&after, I32ValueCondition::NonNegative),
            selected != Some("Err"),
        );
    }
    let inner = PlaceProjection::EnumPayload { variant: "Some".into() };
    assert_eq!(variant::active(&[ok, inner], Some("Ok")), Some(false));
}

#[test]
fn scalar_equalities_require_the_same_enum_value_and_tag() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let result_ty = result_i32_i32_type(&mut types, i32_ty);
    let tuple = types.tuple(vec![result_ty, result_ty, i32_ty]);
    let result = Place::local(String::from("out"), tuple);
    let base = Place::local(String::from("base"), i32_ty);
    let mut cache = I32LeafProjectionCache::default();
    let leaves = cache.leaf_places_for_conditions(&types, &result);
    assert_eq!(leaves.len(), 5);
    let mut aliases = RawCellAddressAliases::default();
    for leaf in &leaves {
        aliases.add_i32_offset(&base, &leaf.place, 1);
    }
    // 同じ式から長さを作る経路があっても、別の経路で成功時だけ長さが変わり得る。
    // 同じタグを持つ別の列挙値や、常に存在する外側の値も区別する。
    let facts = collect_i32_scalar_return_facts_for_value_suffix_cached_with_projection_filter(
        &[], &types, &aliases, &result, &[], &mut cache, |_| true,
    );
    assert!(facts.relations.is_empty(), "{:?}", facts.relations);

    let relation = I32ScalarReturnRelation {
        left_return_projection: leaves[0].suffix.clone(),
        op: ResourceI32RelationOp::Eq,
        right_return_projection: leaves[1].suffix.clone(),
        scalar_ty: i32_ty,
    };
    let merged = super::super::initialized_scalar_flow_return_facts::merge_i32_scalar_return_relation_paths(
        vec![vec![relation.clone()], vec![]],
        &[vec![leaves[0].suffix.clone(), leaves[1].suffix.clone()], vec![leaves[0].suffix.clone()]],
    );
    assert!(merged.is_empty());
    let cached = I32ScalarReturnFacts {
        relations: vec![relation],
        ..Default::default()
    };
    assert!(!apply_i32_scalar_return_facts(
        &mut RawCellAddressAliases::default(), &result, &[], &cached, &types,
    ));
}

fn result_i32_i32_type(types: &mut TypeCtx, i32_ty: crate::types::TypeId) -> crate::types::TypeId {
    types.register_named(
        String::from("Result"),
        TypeKind::Enum {
            is_linear: false,
            name: String::from("Result"),
            type_params: Vec::new(),
            variants: vec![
                EnumVariantInfo {
                    name: String::from("Ok"),
                    payload: Some(i32_ty),
                },
                EnumVariantInfo {
                    name: String::from("Err"),
                    payload: Some(i32_ty),
                },
            ],
        },
    )
}

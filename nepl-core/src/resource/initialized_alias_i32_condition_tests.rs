use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_test_support::local;
use super::model::{I32ValueCondition, Place, ResourceI32RelationOp, ResourceId};

use ResourceI32RelationOp::{Eq, Lt};

#[test]
fn i32_scaled_relation_condition_derives_checked_size_non_negative() {
    let idx = local("idx");
    let argc = local("argc");
    let argc_read = Place::temporary(ResourceId(1), argc.ty);
    let size_tmp = Place::temporary(ResourceId(2), argc.ty);
    let size_local = local("argv_size");
    let size_read = Place::temporary(ResourceId(3), argc.ty);
    let mut aliases = RawCellAddressAliases::default();

    aliases.add_i32_condition(&idx, I32ValueCondition::NonNegative);
    aliases.add_i32_relation(&idx, Lt, &argc);
    let limit = Place::i32_constant(1 << 29, argc.ty);
    aliases.add_i32_relation(&argc, Lt, &limit);
    aliases.copy_alias_if_tracked(&argc, &argc_read);
    aliases.add_i32_scale(&argc_read, &size_tmp, 4);
    aliases.copy_alias_if_tracked(&size_tmp, &size_local);
    aliases.copy_alias_if_tracked(&size_local, &size_read);

    assert_eq!(
        aliases.i32_condition_truth(&size_read, I32ValueCondition::NonNegative),
        Some(true)
    );
    assert_eq!(
        aliases.i32_condition_truth(&size_read, I32ValueCondition::Negative),
        Some(false)
    );
}

#[test]
fn unbounded_products_do_not_preserve_sign_or_nonzero() {
    use I32ValueCondition::{EqZero, NeZero, Negative, NonNegative, Positive};
    let n = local("n");
    let bytes = local("bytes");
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_condition(&n, Positive);
    aliases.add_i32_scale(&n, &bytes, 4);
    for condition in [NonNegative, Positive, Negative, EqZero, NeZero] {
        assert_eq!(aliases.i32_condition_truth(&bytes, condition), None);
    }

    let triple = local("triple");
    aliases.add_i32_scale(&n, &triple, 3);
    assert_eq!(aliases.i32_condition_truth(&triple, NeZero), Some(true));
    assert_eq!(aliases.i32_condition_truth(&triple, Positive), None);

    let negative = local("negative");
    let doubled = local("doubled");
    aliases.add_i32_condition(&negative, Negative);
    aliases.add_i32_scale(&negative, &doubled, 2);
    assert_eq!(aliases.i32_condition_truth(&doubled, Negative), None);
    let lower = Place::i32_constant(i32::MIN / 2, n.ty);
    aliases.add_i32_relation(&lower, ResourceI32RelationOp::Le, &negative);
    assert_eq!(aliases.i32_condition_truth(&doubled, Negative), Some(true));
}

#[test]
fn known_products_and_offsets_keep_the_low_32_bits() {
    use super::initialized_alias_i32_condition_context::I32ConditionQueryContext;

    let n = local("n");
    let bytes = local("bytes");
    let incremented = local("incremented");
    for value in [
        i32::MIN,
        i32::MIN / 4 - 1,
        -1,
        0,
        1,
        i32::MAX / 4,
        1 << 29,
        1 << 30,
        i32::MAX,
    ] {
        let mut aliases = RawCellAddressAliases::default();
        aliases.add_i32_scale(&n, &bytes, 4);
        aliases.add_i32_offset(&n, &incremented, 1);
        aliases.set_i32_value(&n, value);
        let mut context = I32ConditionQueryContext::default();
        for (target, expected) in [
            (&bytes, value.wrapping_mul(4)),
            (&incremented, value.wrapping_add(1)),
        ] {
            assert_eq!(aliases.i32_value(target), Some(expected));
            assert_eq!(
                aliases.i32_value_with_context(target, &mut context),
                Some(expected)
            );
            for condition in [I32ValueCondition::NonNegative, I32ValueCondition::NeZero] {
                assert_eq!(
                    aliases.i32_condition_truth(target, condition),
                    Some(condition.holds(expected))
                );
            }
        }
        assert_eq!(
            aliases.i32_relation_truth(&n, Lt, &incremented),
            Some(value != i32::MAX)
        );
    }
}

#[test]
fn byte_copy_needs_a_representable_number_of_bytes() {
    use super::i32_extent_proof::{
        copied_element_count_from_byte_count, place_covers_scaled_count,
    };
    let n = local("n");
    let bytes = local("bytes");
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_condition(&n, I32ValueCondition::NonNegative);
    aliases.add_i32_scale(&n, &bytes, 4);
    assert!(!place_covers_scaled_count(&aliases, &bytes, &n, 4));
    assert_eq!(
        copied_element_count_from_byte_count(&aliases, &bytes, 4),
        None
    );
    assert_eq!(
        copied_element_count_from_byte_count(&aliases, &bytes, 0),
        None
    );

    let limit = Place::i32_constant(1 << 29, n.ty);
    aliases.add_i32_relation(&n, ResourceI32RelationOp::Le, &limit);
    assert!(!place_covers_scaled_count(&aliases, &bytes, &n, 4));
    aliases.add_i32_relation(&n, Lt, &limit);
    assert!(place_covers_scaled_count(&aliases, &bytes, &n, 4));
    assert_eq!(
        copied_element_count_from_byte_count(&aliases, &bytes, 4),
        Some(n.clone())
    );

    let mut wrapped = RawCellAddressAliases::default();
    wrapped.add_i32_scale(&n, &bytes, 4);
    wrapped.set_i32_value(&n, 1 << 30);
    assert!(!place_covers_scaled_count(&wrapped, &bytes, &n, 4));
    assert_eq!(
        copied_element_count_from_byte_count(&wrapped, &bytes, 4),
        Some(Place::i32_constant(0, n.ty))
    );
}

#[test]
fn reversed_relations_share_a_proof_without_crossing_states() {
    use super::initialized_alias_i32_condition_context::I32ConditionQueryContext;
    let left = local("a");
    let right = local("b");
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_relation(&left, Lt, &right);
    aliases.add_i32_relation(&right, ResourceI32RelationOp::Gt, &left);
    aliases.add_i32_condition(&left, I32ValueCondition::NonNegative);

    let mut context = I32ConditionQueryContext::default();
    assert!(aliases.i32_condition_is_known_true_with_context(
        &right,
        I32ValueCondition::Positive,
        &mut context,
    ));
    assert_eq!(context.relations[&right].len(), 1);
    assert_eq!(
        aliases.i32_condition_truth(&left, I32ValueCondition::Positive),
        None
    );
    aliases.clear(&left);
    assert_eq!(
        aliases.i32_condition_truth(&right, I32ValueCondition::Positive),
        None
    );
}

#[test]
fn i32_relation_condition_cycle_terminates_without_losing_real_proofs() {
    let a = local("a");
    let b = local("b");
    let c = local("c");
    let d = local("d");
    let mut aliases = RawCellAddressAliases::default();

    aliases.add_i32_relation(&a, Eq, &b);
    aliases.add_i32_relation(&b, Eq, &c);
    aliases.add_i32_relation(&c, Eq, &a);
    aliases.add_i32_relation(&c, Eq, &d);
    aliases.add_i32_relation(&d, Eq, &b);
    aliases.add_i32_condition(&d, I32ValueCondition::Positive);

    assert_eq!(
        aliases.i32_condition_truth(&a, I32ValueCondition::Positive),
        Some(true)
    );
    assert_eq!(
        aliases.i32_condition_truth(&a, I32ValueCondition::Negative),
        Some(false)
    );
}

#[test]
fn i32_condition_combines_non_negative_and_non_zero_as_positive() {
    let len = local("len");
    let mut aliases = RawCellAddressAliases::default();

    aliases.add_i32_condition(&len, I32ValueCondition::NonNegative);
    aliases.add_i32_condition(&len, I32ValueCondition::NeZero);

    assert_eq!(
        aliases.i32_condition_truth(&len, I32ValueCondition::Positive),
        Some(true)
    );
    assert_eq!(
        aliases.i32_condition_truth(&len, I32ValueCondition::Negative),
        Some(false)
    );
}

#[test]
fn i32_offset_condition_derives_decremented_positive_is_non_negative() {
    let len = local("len");
    let next_len = local("next_len");
    let mut aliases = RawCellAddressAliases::default();

    aliases.add_i32_condition(&len, I32ValueCondition::NonNegative);
    aliases.add_i32_condition(&len, I32ValueCondition::NeZero);
    aliases.add_i32_offset(&len, &next_len, -1);

    assert_eq!(
        aliases.i32_condition_truth(&next_len, I32ValueCondition::NonNegative),
        Some(true)
    );
    assert_eq!(
        aliases.i32_condition_truth(&next_len, I32ValueCondition::Negative),
        Some(false)
    );
    assert_eq!(aliases.i32_relation_truth(&next_len, Lt, &len), Some(true));
}

/// offset chain で表された exact な i32 値を、条件判定にも利用できることを確認する。
///
/// 関数 summary の return path precondition は `EqZero` や `NeZero` として保存される。
/// そのため `len1 = 0 + 1`, `len2 = len1 + 1` のように offset fact だけで
/// 長さが伝搬した場合でも、条件判定が定数値まで戻って不可能な path を除外する必要がある。
#[test]
fn i32_condition_uses_exact_value_derived_from_offset_chain() {
    let zero = local("zero");
    let len1 = local("len1");
    let len2 = local("len2");
    let mut aliases = RawCellAddressAliases::default();

    aliases.set_i32_value(&zero, 0);
    aliases.add_i32_offset(&zero, &len1, 1);
    aliases.add_i32_offset(&len1, &len2, 1);

    assert_eq!(
        aliases.i32_condition_truth(&len2, I32ValueCondition::EqZero),
        Some(false)
    );
    assert_eq!(
        aliases.i32_condition_truth(&len2, I32ValueCondition::Positive),
        Some(true)
    );
}

#[test]
fn exact_zero_guard_resolves_the_next_offset_without_inventing_a_length() {
    use I32ValueCondition::{EqZero, NeZero, NonNegative, NonPositive};

    let len = local("len");
    let next = local("next");
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_offset(&len, &next, 1);
    aliases.add_i32_condition(&len, NonNegative);
    assert_eq!(aliases.i32_value(&next), None);
    let mut bounded = aliases.clone();
    bounded.add_i32_condition(&len, NonPositive);
    assert_eq!(bounded.i32_value(&next), Some(1));

    aliases.add_i32_condition(&len, EqZero);
    assert_eq!(aliases.i32_value(&len), Some(0));
    assert_eq!(aliases.i32_value(&next), Some(1));
    aliases.add_i32_condition(&len, NeZero);
    assert_eq!(aliases.i32_value(&len), None);
    assert_eq!(aliases.i32_value(&next), None);
}

use super::*;
use crate::types::TypeCtx;
use I32ValueCondition::{Negative, NonNegative, NonPositive, Positive};
use ResourceI32RelationOp::{Gt, Lt};

fn assign(aliases: &mut RawCellAddressAliases, value: &Place, target: &Place, types: &TypeCtx) {
    aliases.prepare_i32_assignment(value, target, types);
    aliases.copy_alias_if_tracked(value, target);
    aliases.clear(value);
}

#[test]
fn assignment_preserves_only_the_sign_implied_by_the_comparison() {
    let types = TypeCtx::new();
    let old = Place::local("old".into(), types.i32());
    let new = Place::local("new".into(), types.i32());
    for (initial, comparison, weak, strict) in [
        (8, Gt, NonNegative, Positive),
        (-8, Lt, NonPositive, Negative),
    ] {
        let mut entry = RawCellAddressAliases::default();
        entry.set_i32_value(&old, initial);
        let mut assigned = entry.clone();
        assigned.add_i32_relation(&new, comparison, &old);
        assign(&mut assigned, &new, &old, &types);
        assert!(assigned.i32_condition_is_known_true(&old, strict));
        assert!(assigned.i32_relation_neighbors(&old, &mut Default::default()).is_empty());
        assert_eq!(assigned.i32_value(&old), None);
        let joined = RawCellAddressAliases::merge_initialized_paths(&[entry, assigned]);
        assert!(joined.i32_condition_is_known_true(&old, weak));
        let mut uncertain = joined;
        uncertain.add_i32_relation(&old, comparison, &new);
        assign(&mut uncertain, &new, &old, &types);
        assert!(!uncertain.i32_condition_is_known_true(&old, NonNegative));
        assert!(!uncertain.i32_condition_is_known_true(&old, NonPositive));
    }
}

#[test]
fn assigning_an_aggregate_forgets_old_fields_but_not_saved_values() {
    use crate::resource::model::PlaceProjection;

    let mut types = TypeCtx::new();
    let int = types.i32();
    let pair = types.tuple(alloc::vec![int, int]);
    let old = Place::local("old".into(), pair);
    let new = Place::local("new".into(), pair);
    let saved = Place::local("saved".into(), int);
    let item = |base: &Place, index: usize| {
        base.clone().with_projection(
            PlaceProjection::TupleField { index, offset_bytes: index * 4 },
            int,
        )
    };
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_relation(&item(&new, 0), Gt, &item(&old, 0));
    aliases.add_i32_difference(&item(&old, 0), &item(&new, 0), &item(&new, 1));
    aliases.copy_alias_if_tracked(&item(&old, 0), &saved);
    assign(&mut aliases, &new, &old, &types);

    let field = item(&old, 0);
    assert_eq!(aliases.i32_relation_truth(&field, Gt, &saved), Some(true));
    assert!(!aliases.i32_relation_neighbors(&field, &mut Default::default())
        .iter().any(|(_, other)| *other == field));
    let sources = aliases.i32_difference_sources(&item(&old, 1));
    assert!(sources.contains(&(saved, field.clone())));
    assert!(!sources.contains(&(field.clone(), field)));
}

#[test]
fn assigning_a_calculated_value_invalidates_references_to_the_old_operand() {
    let types = TypeCtx::new();
    let old = Place::local("old".into(), types.i32());
    let operand = Place::local("operand".into(), types.i32());
    let value = Place::local("value".into(), types.i32());
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_difference(&old, &operand, &value);
    assign(&mut aliases, &value, &old, &types);
    assert!(aliases.i32_difference_sources(&old).is_empty());

    aliases.add_i32_scale(&old, &value, 2);
    assign(&mut aliases, &value, &old, &types);
    assert!(aliases.i32_scaled_source_candidates(&old).is_empty());

    aliases.add_i32_offset(&old, &value, 1);
    assign(&mut aliases, &value, &old, &types);
    assert!(aliases.i32_offset_sources_with_context(&old, &mut Default::default()).is_empty());

    aliases.add_i32_offset(&operand, &value, 1);
    assign(&mut aliases, &value, &old, &types);
    assert_eq!(
        aliases.i32_offset_sources_with_context(&old, &mut Default::default()),
        [(operand, 1)]
    );
}

use crate::types::TypeCtx;

use super::cell_state::CellTable;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_test_support::local;
use super::model::{
    CellState, Place, PlaceProjection, ResourceI32RelationOp, ResourceId, ResourceOffset,
};
use super::place_utils::raw_memory_cell_place;
use super::raw_cell_lifecycle::RawCellLifecycleEvent;

use ResourceI32RelationOp::Lt;

fn unknown_offset(base: &Place) -> Place {
    base.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Unknown),
        base.ty,
    )
}

fn first_field(base: &Place) -> Place {
    base.clone().with_projection(
        PlaceProjection::Field {
            index: 0,
            offset_bytes: 0,
        },
        base.ty,
    )
}

#[test]
fn returning_a_payload_preserves_conditional_field_origins_and_retires_the_source() {
    let input = local("builder");
    let argument = Place::temporary(ResourceId(1), input.ty);
    let payload = local("result").with_projection(
        PlaceProjection::EnumPayload {
            variant: "Ok".into(),
        },
        input.ty,
    );
    let output = local("output");
    let origin = first_field(&input);
    let old = first_field(&payload);
    let field = first_field(&output);
    let mut aliases = RawCellAddressAliases::default();
    aliases.mark(&input);
    aliases.copy_alias_if_tracked(&input, &argument);
    aliases.copy_possible_return_aliases(&[(&first_field(&argument), &old)]);
    assert!(aliases.conditional_aliases_for(&old).contains(&origin));
    let mut retired = alloc::vec::Vec::new();
    aliases.move_returned_owner_aliases(&payload, &output, &mut retired);
    for place in &retired {
        aliases.clear_scalar_facts(place);
    }

    assert!(aliases.conditional_aliases_for(&field).contains(&origin));
    assert!(!aliases.aliases_for(&field).contains(&origin));
    assert!(!aliases.possible_aliases_for(&field).contains(&old));
    assert!(!aliases.possible_aliases_for(&origin).contains(&old));
    let address = |base: &Place| {
        first_field(base).with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Known(0)),
            base.ty,
        )
    };
    assert!(aliases
        .conditional_aliases_for(&address(&output))
        .contains(&address(&input)));
}

#[test]
fn unrelated_conditional_aliases_do_not_change_a_definite_field_transfer() {
    let input = first_field(&local("input"));
    let source = local("source");
    let field = first_field(&source);
    let output = local("output");
    let target = first_field(&output);
    for unrelated in [false, true] {
        let mut aliases = RawCellAddressAliases::default();
        aliases.mark(&input);
        aliases.copy_alias_if_tracked(&input, &field);
        if unrelated {
            let other = local("other");
            let candidate = local("candidate");
            aliases.mark(&other);
            aliases.copy_possible_return_aliases(&[(&other, &candidate)]);
            assert!(aliases.conditional_aliases_for(&candidate).contains(&other));
        }
        assert!(aliases.aliases_for(&field).contains(&input));
        aliases.move_returned_owner_aliases(&source, &output, &mut alloc::vec::Vec::new());
        assert!(!aliases.aliases_for(&target).contains(&input));
        assert!(aliases.conditional_aliases_for(&target).is_empty());
        assert!(!aliases.possible_aliases_for(&target).contains(&field));
    }
}

#[test]
fn unknown_displacements_remain_distinct_after_overwriting_the_base_and_a_result() {
    let base = local("base");
    let left = local("left");
    let right = local("right");
    let saved = local("saved");
    let mut aliases = RawCellAddressAliases::default();
    aliases.mark(&base);
    aliases.set_i32_value(&left, 17);
    aliases.attach_offset_view(&unknown_offset(&base), &left);
    aliases.attach_offset_view(&unknown_offset(&base), &right);
    aliases.copy_alias_if_tracked(&left, &saved);
    assert_eq!(aliases.i32_value(&right), None);
    assert!(aliases.aliases_for(&left).contains(&saved));
    aliases.clear(&left);
    aliases.clear(&base);
    assert_eq!(aliases.i32_value(&saved), Some(17));
    assert_eq!(aliases.i32_value(&right), None);
    assert!(!aliases.aliases_for(&right).contains(&saved));
    assert!(aliases.conditional_aliases_for(&right).contains(&saved));
}

#[test]
fn merged_unknown_displacements_preserve_both_possible_bases() {
    let target = local("result");
    let left = local("left");
    let right = local("right");
    let path = |base: &Place| {
        let mut aliases = RawCellAddressAliases::default();
        aliases.mark(base);
        aliases.attach_offset_view(&unknown_offset(base), &target);
        aliases
    };
    let merged = RawCellAddressAliases::merge_initialized_paths(&[path(&left), path(&right)]);
    let possible = merged.conditional_aliases_for(&target);
    assert!(possible.contains(&unknown_offset(&left)));
    assert!(possible.contains(&unknown_offset(&right)));
    assert_eq!(merged.aliases_for(&target), alloc::vec![target]);
}

#[test]
fn a_store_through_an_unknown_displacement_invalidates_only_possible_destinations() {
    let mut types = TypeCtx::new();
    let ty = types.i32();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(ty);
    let base = Place::local("base".into(), ty);
    let left = Place::local("left".into(), ty);
    let right = Place::local("right".into(), ty);
    let other = Place::local("other".into(), ty);
    let cell = |address: &Place| raw_memory_cell_place(address, ty);
    let mut aliases = RawCellAddressAliases::default();
    aliases.mark(&base);
    aliases.attach_offset_view(&unknown_offset(&base), &left);
    aliases.attach_offset_view(&unknown_offset(&base), &right);
    let mut cells = CellTable::default();
    for address in [&base, &right, &other] {
        cells.mark_initialized(&cell(address));
    }
    cells.apply_raw_cell_lifecycle_event(
        RawCellLifecycleEvent::StoreValue {
            address: &left,
            value: &Place::i32_constant(7, ty),
            stored_ty: ty,
        },
        &mut aliases,
        &types,
    );
    for address in [&left, &other] {
        assert_eq!(cells.availability_state(&cell(address)), CellState::Initialized(ty));
    }
    for address in [&base, &right] {
        assert_eq!(cells.availability_state(&cell(address)), CellState::MaybeMoved);
    }
}

#[test]
fn raw_address_view_origin_does_not_replace_scalar_value_origin() {
    let i = local("i");
    let i_read = Place::temporary(ResourceId(1), i.ty);
    let view_source = i_read.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Unknown),
        i.ty,
    );
    let sub_output = Place::temporary(ResourceId(2), i.ty);
    let im1 = local("im1");
    let im1_read = Place::temporary(ResourceId(3), i.ty);
    let prev_off = Place::temporary(ResourceId(4), i.ty);
    let len = local("len");
    let mut aliases = RawCellAddressAliases::default();

    aliases.copy_alias_if_tracked(&i, &i_read);
    aliases.record_raw_address_view_origin(&view_source, &sub_output);
    aliases.copy_alias_if_tracked(&sub_output, &im1);
    aliases.copy_alias_if_tracked(&im1, &im1_read);
    aliases.add_i32_scale(&im1_read, &prev_off, 4);
    aliases.add_i32_relation(&im1, Lt, &len);

    assert_eq!(
        aliases.canonicalize(&sub_output),
        i.clone().with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Unknown),
            i.ty
        )
    );
    assert_eq!(aliases.canonicalize_scalar(&im1), im1);
    assert_eq!(aliases.i32_scaled_source(&prev_off), Some((im1.clone(), 4)));
    assert_eq!(aliases.i32_relation_truth(&im1_read, Lt, &len), Some(true));
}

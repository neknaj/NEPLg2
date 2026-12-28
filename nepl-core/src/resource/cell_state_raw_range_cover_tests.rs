extern crate alloc;

use alloc::boxed::Box;
use alloc::string::String;

use crate::resource::{I32ArithmeticPrimitive, ResourceScalar};
use crate::types::{TypeCtx, TypeId};

use super::cell_state::CellTable;
use super::cell_state_raw_range::InitializedRawRangeUnit;
use super::i32_call_facts::record_direct_call_i32_facts;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{
    I32ValueCondition, Place, PlaceProjection, PlaceRoot, ResourceCallTarget, ResourceI32RelationOp,
    ResourceId, ResourceOffset,
};
use super::place_utils::raw_memory_cell_place;

fn local(name: &str) -> Place {
    Place::local(String::from(name), TypeId(1))
}

#[test]
fn subrange_transfers_require_the_same_start_and_both_bounds() {
    let types = TypeCtx::new();
    let ty = types.u8();
    let base = local("base");
    let target = local("target");
    let count = local("count");
    let start = local("start");
    let end = local("end");
    let difference = local("difference");
    let source = |offset: &Place| base.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Symbolic { place: Box::new(offset.clone()) }),
        base.ty,
    );
    let mut cells = CellTable::default();
    cells.mark_initialized_raw_byte_range(&base, &count, InitializedRawRangeUnit::Bytes, ty);
    let copy = |aliases: &RawCellAddressAliases, offset: &Place| {
        let address = source(offset);
        let result = cells.copy_initialized_raw_byte_ranges_for_bulk_copy(
            &address, &target, &difference, aliases,
        );
        assert_eq!(cells.raw_range_initialized_for_count(&address, &difference, ty, aliases),
            !result.is_empty());
        result
    };
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_difference(&end, &start, &difference);
    aliases.add_i32_condition(&start, I32ValueCondition::NonNegative);
    aliases.add_i32_relation(&start, ResourceI32RelationOp::Le, &end);
    assert!(copy(&aliases, &start).is_empty());
    aliases.add_i32_relation(&end, ResourceI32RelationOp::Le, &count);
    let transferred = copy(&aliases, &start);
    assert_eq!(transferred.len(), 1);
    assert_eq!(transferred[0].address(), &target);
    assert_eq!(transferred[0].count(), &difference);
    assert!(copy(&aliases, &local("different_start")).is_empty());
    aliases.clear(&count);
    assert!(copy(&aliases, &start).is_empty());
    let mut wrapped = RawCellAddressAliases::default();
    wrapped.add_i32_difference(&end, &start, &difference);
    wrapped.add_i32_relation(&end, ResourceI32RelationOp::Le, &count);
    wrapped.add_i32_relation(&start, ResourceI32RelationOp::Le, &end);
    assert!(copy(&wrapped, &start).is_empty());
    let mut reversed = RawCellAddressAliases::default();
    reversed.add_i32_difference(&end, &start, &difference);
    reversed.add_i32_condition(&start, I32ValueCondition::NonNegative);
    reversed.add_i32_relation(&end, ResourceI32RelationOp::Le, &count);
    assert!(copy(&reversed, &start).is_empty());
}

#[test]
fn constant_displacement_uses_the_guaranteed_count_and_the_entire_access_width() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let base = Place::local("data".into(), ty);
    let count = Place::local("n".into(), ty);
    let mut cells = CellTable::default();
    cells.mark_initialized_raw_byte_range(&base, &count, InitializedRawRangeUnit::Bytes, ty);
    let read = |aliases: &RawCellAddressAliases, offset| {
        let address = base.clone().with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Known(offset)),
            ty,
        );
        cells.raw_cell_initialized_by_byte_range(&address, ty, aliases, &types)
    };
    let mut aliases = RawCellAddressAliases::default();
    assert!(!read(&aliases, 0));
    aliases.add_i32_condition(&count, I32ValueCondition::Positive);
    assert!(!read(&aliases, 0));
    let limit = Place::i32_constant(5, ty);
    aliases.add_i32_relation(&limit, ResourceI32RelationOp::Le, &count);
    assert!(read(&aliases, 1));
    assert!(!read(&aliases, 2));
    assert!(!read(&aliases, usize::MAX));
    aliases.clear(&count);
    assert!(!read(&aliases, 1));
}

fn guarded_word_read(
    known: usize,
    configure: impl FnOnce(&mut RawCellAddressAliases, &Place, &Place, &Place),
) -> bool {
    let types = TypeCtx::new();
    let ty = types.i32();
    let address = Place::local("data".into(), ty);
    let total = Place::local("total".into(), ty);
    let index = Place::local("index".into(), ty);
    let remaining = Place::temporary(ResourceId(1), ty);
    let mut aliases = RawCellAddressAliases::default();
    configure(&mut aliases, &total, &index, &remaining);
    let loaded = Place {
        root: address.root.clone(),
        projections: alloc::vec![
            PlaceProjection::StorageOffset(ResourceOffset::Symbolic {
                place: Box::new(index),
            }),
            PlaceProjection::StorageOffset(ResourceOffset::Known(known)),
        ],
        ty,
    };
    let mut cells = CellTable::default();
    cells.mark_initialized_raw_byte_range(&address, &total, InitializedRawRangeUnit::Bytes, ty);
    cells.raw_cell_initialized_by_byte_range(&loaded, ty, &aliases, &types)
}

#[test]
fn byte_range_uses_the_minimum_remaining_length_including_the_whole_load() {
    for (displacement, bound, expected) in [(0, 4, true), (13, 17, true), (13, 16, false)] {
        let covered = guarded_word_read(displacement, |aliases, total, index, remaining| {
            aliases.add_i32_condition(index, I32ValueCondition::NonNegative);
            aliases.add_i32_relation(index, ResourceI32RelationOp::Lt, total);
            aliases.add_i32_difference(total, index, remaining);
            let limit = Place::i32_constant(bound, total.ty);
            aliases.add_i32_relation(remaining, ResourceI32RelationOp::Ge, &limit);
        });
        assert_eq!(covered, expected, "displacement={displacement} lower={bound}");
    }
}

#[test]
fn byte_range_accepts_reversed_strict_guard_and_copied_operands() {
    assert!(guarded_word_read(16, |aliases, total, index, remaining| {
        aliases.add_i32_condition(index, I32ValueCondition::NonNegative);
        aliases.add_i32_condition(total, I32ValueCondition::NonNegative);
        let count_read = Place::temporary(ResourceId(2), total.ty);
        let index_read = Place::temporary(ResourceId(3), index.ty);
        let size = Place::temporary(ResourceId(4), index.ty);
        aliases.copy_alias_if_tracked(total, &count_read);
        aliases.copy_alias_if_tracked(index, &index_read);
        aliases.add_i32_difference(&count_read, &index_read, remaining);
        aliases.set_i32_value(&size, 19);
        aliases.add_i32_relation(&size, ResourceI32RelationOp::Lt, remaining);
    }));
}

#[test]
fn byte_range_keeps_the_difference_when_attaching_an_offset_view() {
    for (bound, expected) in [(17, true), (16, false)] {
        let covered = guarded_word_read(13, |aliases, total, index, remaining| {
            aliases.mark(total);
            aliases.add_i32_condition(total, I32ValueCondition::NonNegative);
            aliases.add_i32_condition(index, I32ValueCondition::NonNegative);
            let count = Place::temporary(ResourceId(2), total.ty);
            let pos = Place::temporary(ResourceId(3), index.ty);
            aliases.copy_alias_if_tracked(total, &count);
            aliases.copy_alias_if_tracked(index, &pos);
            let source = count.clone().with_projection(
                PlaceProjection::StorageOffset(ResourceOffset::Unknown),
                total.ty,
            );
            record_direct_call_i32_facts(
                aliases,
                &ResourceCallTarget::User {
                    name: "sub__i32_i32__i32__pure".into(),
                    scalar: Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Sub)),
                    non_owning_address_view: false,
                    type_args: alloc::vec![],
                },
                remaining,
                &[count, pos],
            );
            assert!(aliases.raw_address_view_source_is_known(&source));
            aliases.attach_offset_view(&source, remaining);
            let limit = Place::i32_constant(bound, total.ty);
            aliases.add_i32_relation(remaining, ResourceI32RelationOp::Ge, &limit);
        });
        assert_eq!(covered, expected, "lower={bound}");
    }
}

#[test]
fn byte_range_rejects_proof_from_another_difference_with_the_same_unknown_offset() {
    assert!(!guarded_word_read(0, |aliases, total, index, remaining| {
        aliases.mark(total);
        aliases.add_i32_condition(total, I32ValueCondition::NonNegative);
        aliases.add_i32_condition(index, I32ValueCondition::NonNegative);
        let source = total.clone().with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Unknown),
            total.ty,
        );
        let other = Place::local("other".into(), total.ty);
        let result = Place::temporary(ResourceId(4), total.ty);
        aliases.add_i32_difference(total, index, remaining);
        aliases.attach_offset_view(&source, remaining);
        aliases.add_i32_difference(total, &other, &result);
        aliases.attach_offset_view(&source, &result);
        let limit = Place::i32_constant(4, total.ty);
        aliases.add_i32_relation(&result, ResourceI32RelationOp::Ge, &limit);
    }));
}

#[test]
fn byte_range_resolves_an_intermediate_address_and_preserves_all_displacements() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let data = local("data");
    let total = local("length");
    let index = local("position");
    let remaining = local("left");
    let record = local("record");
    let indexed = data.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Symbolic {
            place: Box::new(index.clone()),
        }),
        ty,
    );
    let mut cells = CellTable::default();
    cells.mark_initialized_raw_byte_range(&data, &total, InitializedRawRangeUnit::Bytes, ty);
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_condition(&index, I32ValueCondition::NonNegative);
    aliases.add_i32_relation(&index, ResourceI32RelationOp::Lt, &total);
    aliases.add_i32_difference(&total, &index, &remaining);
    aliases.add_i32_relation(&remaining, ResourceI32RelationOp::Ge, &Place::i32_constant(19, ty));
    aliases.attach_offset_view(&indexed, &record);
    let read = |base: &Place, tail: ResourceOffset, aliases: &RawCellAddressAliases| {
        let address = base.clone()
            .with_projection(PlaceProjection::StorageOffset(ResourceOffset::Known(7)), ty)
            .with_projection(PlaceProjection::StorageOffset(tail), ty);
        cells.raw_cell_initialized_by_byte_range(&address, ty, aliases, &types)
    };
    assert!(read(&record, ResourceOffset::Known(8), &aliases));
    assert!(!read(&record, ResourceOffset::Known(9), &aliases));
    assert!(!read(&record, ResourceOffset::Unknown, &aliases));
    assert!(!read(&local("other"), ResourceOffset::Known(8), &aliases));
    aliases.clear(&record);
    assert!(!read(&record, ResourceOffset::Known(8), &aliases));
}

#[test]
fn byte_range_rejects_an_unproved_sign_or_a_wrapped_remaining_length() {
    for (total_value, index_value) in [
        (None, Some(1)),
        (Some(i32::MIN), Some(1)),
        (Some(5), None),
        (Some(5), Some(-1)),
    ] {
        assert!(!guarded_word_read(0, |aliases, total, index, remaining| {
            if let Some(value) = total_value {
                aliases.set_i32_value(total, value);
            }
            if let Some(value) = index_value {
                aliases.set_i32_value(index, value);
            }
            aliases.add_i32_difference(total, index, remaining);
            let limit = Place::i32_constant(4, total.ty);
            aliases.add_i32_relation(remaining, ResourceI32RelationOp::Ge, &limit);
        }));
    }
}

#[test]
fn byte_range_rejects_a_wrapped_end_even_if_it_compares_below_the_count() {
    assert!(!guarded_word_read(0, |aliases, total, index, end| {
        aliases.set_i32_value(total, i32::MAX);
        aliases.set_i32_value(index, i32::MAX - 1);
        aliases.add_i32_offset(index, end, 4);
        assert_eq!(aliases.i32_value(end), Some(i32::MIN + 2));
        assert_eq!(
            aliases.i32_relation_truth(end, ResourceI32RelationOp::Le, total),
            Some(true)
        );
    }));
}

#[test]
fn byte_range_rejects_a_different_extent_index_or_operand_order() {
    for choice in 0..3 {
        assert!(!guarded_word_read(0, |aliases, total, index, remaining| {
            aliases.add_i32_condition(total, I32ValueCondition::NonNegative);
            aliases.add_i32_condition(index, I32ValueCondition::NonNegative);
            let other = Place::temporary(ResourceId(2), index.ty);
            let (lhs, rhs) = match choice {
                0 => (&other, index),
                1 => (total, &other),
                _ => (index, total),
            };
            aliases.add_i32_difference(lhs, rhs, remaining);
            let limit = Place::i32_constant(4, total.ty);
            aliases.add_i32_relation(remaining, ResourceI32RelationOp::Ge, &limit);
        }));
    }
}

#[test]
fn byte_range_requires_the_same_difference_on_every_incoming_path() {
    assert!(!guarded_word_read(0, |aliases, total, index, remaining| {
        aliases.add_i32_condition(total, I32ValueCondition::NonNegative);
        aliases.add_i32_condition(index, I32ValueCondition::NonNegative);
        aliases.add_i32_difference(total, index, remaining);
        let limit = Place::i32_constant(4, total.ty);
        aliases.add_i32_relation(remaining, ResourceI32RelationOp::Ge, &limit);
        let mut other = aliases.clone();
        other.clear(index);
        other.add_i32_condition(index, I32ValueCondition::NonNegative);
        *aliases = RawCellAddressAliases::merge_paths(&[aliases.clone(), other]);
    }));
}

#[test]
fn element_range_accepts_guarded_scaled_symbolic_offset() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let address = local("p");
    let len = local("len");
    let source = local("i");
    let offset = Place::temporary(ResourceId(1), ty);
    let loaded = Place {
        root: PlaceRoot::Local(String::from("p")),
        projections: alloc::vec![PlaceProjection::StorageOffset(ResourceOffset::Symbolic {
            place: Box::new(offset.clone()),
        })],
        ty,
    };
    let mut cells = CellTable::default();
    let mut raw_aliases = RawCellAddressAliases::default();

    cells.mark_initialized_raw_byte_range(
        &address,
        &len,
        InitializedRawRangeUnit::Elements { stride: 4 },
        ty,
    );
    raw_aliases.add_i32_scale(&source, &offset, 4);
    raw_aliases.add_i32_condition(&source, I32ValueCondition::NonNegative);
    raw_aliases.add_i32_relation(&source, ResourceI32RelationOp::Lt, &len);

    assert!(cells.raw_cell_initialized_by_byte_range(&loaded, ty, &raw_aliases, &types));
}

#[test]
fn byte_range_accepts_guarded_symbolic_offset_copied_from_local() {
    let types = TypeCtx::new();
    let ty = types.u8();
    let address = local("p");
    let len = local("len");
    let source = local("i");
    let offset = Place::temporary(ResourceId(1), ty);
    let loaded = Place {
        root: PlaceRoot::Local(String::from("p")),
        projections: alloc::vec![PlaceProjection::StorageOffset(ResourceOffset::Symbolic {
            place: Box::new(offset.clone()),
        })],
        ty,
    };
    let mut cells = CellTable::default();
    let mut raw_aliases = RawCellAddressAliases::default();

    cells.mark_initialized_raw_byte_range(&address, &len, InitializedRawRangeUnit::Bytes, ty);
    raw_aliases.add_i32_condition(&source, I32ValueCondition::NonNegative);
    raw_aliases.add_i32_relation(&source, ResourceI32RelationOp::Lt, &len);
    raw_aliases.copy_scalar_facts_if_tracked(&source, &offset);

    assert!(cells.raw_cell_initialized_by_byte_range(&loaded, ty, &raw_aliases, &types));
}

#[test]
fn byte_range_accepts_i32_load_when_larger_affine_guard_covers_access_end() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let address = local("p");
    let used = local("used");
    let off = local("off");
    let header_end = local("header_end");
    let loaded = Place {
        root: PlaceRoot::Local(String::from("p")),
        projections: alloc::vec![
            PlaceProjection::StorageOffset(ResourceOffset::Symbolic {
                place: Box::new(off.clone()),
            }),
            PlaceProjection::StorageOffset(ResourceOffset::Known(16)),
        ],
        ty,
    };
    let mut cells = CellTable::default();
    let mut raw_aliases = RawCellAddressAliases::default();

    cells.mark_initialized_raw_byte_range(&address, &used, InitializedRawRangeUnit::Bytes, ty);
    raw_aliases.add_i32_condition(&off, I32ValueCondition::NonNegative);
    raw_aliases.add_i32_offset(&off, &header_end, 24);
    raw_aliases.add_i32_relation(&header_end, ResourceI32RelationOp::Le, &used);

    assert!(!cells.raw_cell_initialized_by_byte_range(&loaded, ty, &raw_aliases, &types));
    raw_aliases.add_i32_condition(&header_end, I32ValueCondition::NonNegative);
    assert!(cells.raw_cell_initialized_by_byte_range(&loaded, ty, &raw_aliases, &types));
}

#[test]
fn byte_range_accepts_i32_load_after_affine_guard_source_is_copied_to_temporary() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let address = local("p");
    let used_ptr = local("used_ptr");
    let used_cell = raw_memory_cell_place(&used_ptr, ty);
    let off = local("off");
    let off_read = Place::temporary(ResourceId(1), ty);
    let access_end = Place::temporary(ResourceId(2), ty);
    let loaded = Place {
        root: PlaceRoot::Local(String::from("p")),
        projections: alloc::vec![PlaceProjection::StorageOffset(ResourceOffset::Symbolic {
            place: Box::new(off_read.clone()),
        })],
        ty,
    };
    let mut cells = CellTable::default();
    let mut raw_aliases = RawCellAddressAliases::default();

    cells.mark_initialized_raw_byte_range(&address, &used_cell, InitializedRawRangeUnit::Bytes, ty);
    raw_aliases.add_i32_condition(&off, I32ValueCondition::NonNegative);
    raw_aliases.add_i32_offset(&off, &access_end, 4);
    raw_aliases.add_i32_relation(&access_end, ResourceI32RelationOp::Le, &used_cell);
    raw_aliases.copy_alias_if_tracked(&off, &off_read);

    assert!(!cells.raw_cell_initialized_by_byte_range(&loaded, ty, &raw_aliases, &types));
    let largest_start = Place::i32_constant(i32::MAX - 4, ty);
    raw_aliases.add_i32_relation(&off, ResourceI32RelationOp::Le, &largest_start);
    assert!(cells.raw_cell_initialized_by_byte_range(&loaded, ty, &raw_aliases, &types));
}

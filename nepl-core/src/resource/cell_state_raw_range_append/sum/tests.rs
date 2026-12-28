use super::*;
use crate::resource::cell_state_raw_range::ProjectedRawByteRanges;
use crate::resource::model::{PlaceProjection, ResourceOffset};
use crate::types::TypeCtx;
use alloc::boxed::Box;

fn symbol(count: &Place) -> ResourceOffset {
    ResourceOffset::Symbolic { place: Box::new(count.clone()) }
}

#[test]
fn an_appended_sum_requires_identical_storage_count_and_element_type() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let base = Place::local("bytes".into(), ty);
    let used = Place::local("used".into(), ty);
    let other = Place::local("other".into(), ty);
    let added = Place::local("added".into(), ty);
    let total = Place::local("total".into(), ty);
    let bytes = InitializedRawRangeUnit::Bytes;
    for (storage, displacement, unit, value_ty, length, accepted) in [
        (&base, symbol(&used), bytes, types.u8(), &added, true),
        (&base, ResourceOffset::Known(4), bytes, types.u8(), &added, true),
        (&other, symbol(&used), bytes, types.u8(), &added, false),
        (&base, symbol(&other), bytes, types.u8(), &added, false),
        (&base, ResourceOffset::Unknown, bytes, types.u8(), &added, false),
        (&base, ResourceOffset::Known(3), bytes, types.u8(), &added, false),
        (&base, ResourceOffset::Known(5), bytes, types.u8(), &added, false),
        (&base, symbol(&used), bytes, ty, &added, false),
        (&base, symbol(&used), InitializedRawRangeUnit::Elements { stride: 1 }, types.u8(), &added, false),
        (&base, symbol(&used), bytes, types.u8(), &other, false),
    ] {
        let mut aliases = RawCellAddressAliases::default();
        aliases.set_i32_value(&used, 4);
        aliases.set_i32_value(&added, 3);
        let mut cells = CellTable::default();
        cells.mark_initialized_raw_byte_range(&base, &used, bytes, types.u8());
        let suffix = storage.clone().with_projection(
            PlaceProjection::StorageOffset(displacement), ty,
        );
        let mut writes = ProjectedRawByteRanges::default();
        writes.push(&suffix, length, unit, value_ty, &aliases);
        writes.apply_counted(&mut cells, &aliases);
        cells.record_initialized_byte_sum(&mut aliases, &total, &added, &used);
        let combined = cells.initialized_raw_byte_ranges().iter().any(|range| {
            range.address == base && range.count == total && range.ty == types.u8()
        });
        assert_eq!(combined, accepted, "{suffix:?} {unit:?} {value_ty:?} {length:?}");
    }
}

#[test]
fn an_appended_count_cannot_wrap_or_exceed_the_proven_capacity() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let used = Place::local("used".into(), ty);
    let added = Place::local("added".into(), ty);
    let capacity = Place::local("capacity".into(), ty);
    let remaining = Place::local("remaining".into(), ty);
    let mut aliases = RawCellAddressAliases::default();
    for value in [&used, &added] {
        aliases.add_i32_condition(value, I32ValueCondition::NonNegative);
    }
    assert!(!sum_fits(&aliases, &used, &added));
    aliases.add_i32_difference(&capacity, &used, &remaining);
    aliases.add_i32_relation(&added, ResourceI32RelationOp::Le, &remaining);
    assert!(!sum_fits(&aliases, &used, &added));
    aliases.add_i32_condition(&capacity, I32ValueCondition::NonNegative);
    assert!(sum_fits(&aliases, &used, &added));
    assert!(sum_fits(&aliases, &added, &used));
    aliases.clear(&capacity);
    assert!(!sum_fits(&aliases, &used, &added));

    for (head, tail, fits) in [
        (i32::MAX, 0, true),
        (i32::MAX - 1, 1, true),
        (i32::MAX, 1, false),
        (-1, 1, false),
        (3, -1, false),
    ] {
        let mut aliases = RawCellAddressAliases::default();
        aliases.set_i32_value(&used, head);
        aliases.set_i32_value(&added, tail);
        assert_eq!(sum_fits(&aliases, &used, &added), fits);
    }
}

#[test]
fn appending_a_stored_cell_requires_its_exact_offset_width_and_upper_bound() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.u8());
    let ty = types.i32();
    let data = Place::local("data".into(), ty);
    let used = Place::local("used".into(), ty);
    let other = Place::local("other".into(), ty);
    let capacity = Place::local("capacity".into(), ty);
    let step = Place::local("step".into(), ty);
    let total = Place::local("total".into(), ty);
    for (offset, width, bounded, omit_store, expected) in [
        (&used, 1, true, false, true),
        (&other, 1, true, false, false),
        (&used, 2, true, false, false),
        (&used, 1, false, false, false),
        (&used, 1, true, true, false),
    ] {
        let mut aliases = RawCellAddressAliases::default();
        aliases.add_i32_condition(&used, I32ValueCondition::NonNegative);
        aliases.set_i32_value(&step, width);
        if bounded {
            aliases.set_i32_value(&capacity, 16);
            aliases.add_i32_relation(&used, ResourceI32RelationOp::Lt, &capacity);
        }
        let mut cells = CellTable::default();
        cells.mark_initialized_raw_byte_range(
            &data, &used, InitializedRawRangeUnit::Bytes, types.u8(),
        );
        if !omit_store {
            let cell = data.clone()
                .with_projection(PlaceProjection::StorageOffset(symbol(offset)), ty)
                .with_projection(PlaceProjection::Deref, types.u8());
            cells.mark_initialized_param_cell(&types, &cell);
        }
        cells.record_initialized_byte_sum(&mut aliases, &total, &used, &step);
        let recorded = cells.initialized_raw_byte_ranges().iter().any(|range| {
            range.address == data && range.count == total && range.ty == types.u8()
        });
        assert_eq!(recorded, expected, "{offset:?} {width} {bounded} {omit_store}");
    }
}

#[test]
fn assigning_the_sum_expires_the_previous_symbolic_tail() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let base = Place::local("data".into(), ty);
    let used = Place::local("used".into(), ty);
    let suffix = base.clone().with_projection(
        PlaceProjection::StorageOffset(symbol(&used)), ty,
    );
    let added = Place::local("added".into(), ty);
    let total = Place::local("total".into(), ty);
    let mut aliases = RawCellAddressAliases::default();
    aliases.set_i32_value(&used, 4);
    aliases.set_i32_value(&added, 3);
    aliases.set_i32_value(&total, 7);
    let mut cells = CellTable::default();
    let bytes = InitializedRawRangeUnit::Bytes;
    for cell_ty in [types.u8(), ty] {
        cells.add_initialized_raw_byte_range(&base, &used, bytes, cell_ty);
    }
    let mut writes = ProjectedRawByteRanges::default();
    for cell_ty in [types.u8(), ty] {
        writes.push(&suffix, &added, bytes, cell_ty, &aliases);
    }
    writes.apply_counted(&mut cells, &aliases);
    cells.record_initialized_byte_sum(&mut aliases, &total, &used, &added);
    cells.clear_initialized_raw_byte_ranges_through_value(&used);
    aliases.copy_alias_if_tracked(&total, &used);
    cells.copy_initialized_raw_byte_ranges_through_value_aliases(&total, &used, &aliases);
    for cell_ty in [types.u8(), ty] {
        assert!(cells.initialized_raw_byte_ranges().iter().any(|range| {
            range.address == base && range.count == used && range.ty == cell_ty
        }));
    }
    assert!(cells.initialized_raw_byte_ranges().iter().all(|range| range.address != suffix));
    assert!(!cells.raw_cell_initialized_by_byte_range(&suffix, types.u8(), &aliases, &types));
}

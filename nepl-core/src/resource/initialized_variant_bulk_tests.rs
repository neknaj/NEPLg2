use super::*;
use alloc::boxed::Box;
use crate::resource::initialized_variant::PendingRangeWrite;
use crate::resource::model::{I32ValueCondition, ResourceI32RelationOp, ResourceMatchPattern};

#[test]
fn an_overwrite_through_a_pointer_also_invalidates_the_owner_range() {
    let mut types = TypeCtx::new();
    let ty = types.i32();
    let byte = types.u8();
    let memory = types.register_named("Memory".into(), crate::types::TypeKind::Struct {
        name: "Memory".into(),
        type_params: Vec::new(),
        fields: alloc::vec![ty],
        field_names: alloc::vec!["raw".into()],
    });
    let address = Place::local("allocation".into(), memory).with_projection(
        PlaceProjection::Field { index: 0, offset_bytes: 0 }, ty,
    );
    let pointer = Place::local("view".into(), ty);
    let result = Place::local("result".into(), ty);
    let used = Place::i32_constant(4, ty);
    for (alias, offset, retained) in [
        (Some(true), 1, false),
        (Some(false), 1, false),
        (Some(true), 4, true),
        (Some(false), 4, true),
        (None, 1, true),
    ] {
        let mut aliases = RawCellAddressAliases::default();
        aliases.mark(&address);
        match alias {
            Some(true) => aliases.copy_alias_if_tracked(&address, &pointer),
            Some(false) => aliases.copy_possible_return_aliases(&[(&address, &pointer)]),
            None => aliases.mark(&pointer),
        }
        let destination = aliases.canonicalize(&pointer).with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Known(offset)), ty,
        );
        let mut cells = CellTable::default();
        cells.add_initialized_raw_byte_range(
            &address, &used, InitializedRawRangeUnit::Bytes, byte,
        );
        let mut pending = PendingVariantRawCellInitializations::default();
        pending.invalidate_transfer(
            &types, &mut cells, &aliases, &result, &destination, Some(1), Some(byte),
        );
        let complete = cells.initialized_raw_byte_ranges().iter().any(|range| {
            range.address == address && range.count == used && range.ty == byte
        });
        assert_eq!(complete, retained, "{alias:?} {offset}");
    }
}

#[test]
fn only_a_successful_transfer_at_the_exact_end_extends_an_initialized_prefix() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let bytes = InitializedRawRangeUnit::Bytes;
    let place = |name: &str| Place::local(name.into(), ty);
    let data = place("data");
    let other = place("other");
    let used = place("used");
    let added = place("added");
    let remaining = place("remaining");
    let capacity = place("capacity");
    let result = place("result");
    let total = place("total");
    let at = |p: &Place| ResourceOffset::Symbolic { place: Box::new(p.clone()) };
    for (base, offset, variant, valid) in [
        (&data, at(&used), "Ok", true),
        (&data, at(&used), "Err", false),
        (&other, at(&used), "Ok", false),
        (&data, at(&other), "Ok", false),
        (&data, ResourceOffset::Known(3), "Ok", false),
        (&data, ResourceOffset::Known(5), "Ok", false),
        (&data, ResourceOffset::Unknown, "Ok", false),
    ] {
        let mut aliases = RawCellAddressAliases::default();
        aliases.set_i32_value(&used, 4);
        aliases.set_i32_value(&capacity, 32);
        aliases.add_i32_condition(&added, I32ValueCondition::NonNegative);
        aliases.add_i32_difference(&capacity, &used, &remaining);
        aliases.add_i32_relation(&added, ResourceI32RelationOp::Le, &remaining);
        let mut cells = CellTable::default();
        cells.add_initialized_raw_byte_range(&data, &used, bytes, types.u8());
        let destination = base.clone().with_projection(
            PlaceProjection::StorageOffset(offset.clone()), ty,
        );
        let mut pending = PendingVariantRawCellInitializations::default();
        pending.invalidate_transfer(
            &types, &mut cells, &aliases, &result, &destination, None, Some(types.u8()),
        );
        pending.push_unique_byte_range(PendingVariantRawByteRangeInitialization {
            result: result.clone(),
            variant: "Ok".into(),
            address_arg: destination,
            address_suffix: Vec::new(),
            address_ty: ty,
            count: PendingVariantRawByteRangeCount::ArgProjection {
                arg: added.clone(), suffix: Vec::new(), ty,
            },
            unit: bytes,
            ty: types.u8(),
            write: PendingRangeWrite::Transfer,
        });
        pending.apply_variant(
            &types, &mut cells, &mut aliases, &result,
            &ResourceMatchPattern::Variant(variant.into()), None,
        );
        cells.record_initialized_byte_sum(&mut aliases, &total, &used, &added);
        let extended = cells.initialized_raw_byte_ranges().iter().any(|range| {
            range.address == data && range.count == total && range.ty == types.u8()
        });
        assert_eq!(extended, valid, "{base:?} {offset:?} {variant}");
    }
}

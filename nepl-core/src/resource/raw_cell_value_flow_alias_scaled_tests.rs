extern crate alloc;

use alloc::{boxed::Box, string::String, vec};

use crate::types::{TypeCtx, TypeKind};

use super::cell_state::CellTable;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, PlaceProjection, PlaceRoot, ResourceOffset};
use super::place_utils::raw_memory_cell_place;
use super::raw_cell_value_flow::RawCellValueFlowKind;

#[test]
fn raw_value_flow_alias_matching_normalizes_scaled_symbolic_offsets() {
    let (types, owned_ty) = non_copy_type_context();
    let base = Place {
        root: PlaceRoot::Local(String::from("storage")),
        projections: vec![],
        ty: types.i32(),
    };
    let index = Place {
        root: PlaceRoot::Local(String::from("i")),
        projections: vec![],
        ty: types.i32(),
    };
    let byte_offset = Place {
        root: PlaceRoot::Local(String::from("byte_off")),
        projections: vec![],
        ty: types.i32(),
    };
    let symbolic_address = base.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Symbolic {
            place: Box::new(byte_offset.clone()),
        }),
        types.i32(),
    );
    let scaled_address = base.with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::ScaledSymbolic {
            place: Box::new(index.clone()),
            scale: 4,
        }),
        types.i32(),
    );
    let scaled_cell = raw_memory_cell_place(&scaled_address, owned_ty);
    let mut raw_aliases = RawCellAddressAliases::default();
    let mut cells = CellTable::default();

    raw_aliases.add_i32_scale(&index, &byte_offset, 4);
    cells.record_raw_cell_value_flow_with_aliases(
        &raw_aliases,
        &symbolic_address,
        owned_ty,
        RawCellValueFlowKind::DropLoadedCell,
    );

    assert!(cells.raw_cell_value_flow_available_with_aliases(
        &raw_aliases,
        &scaled_cell,
        owned_ty,
        RawCellValueFlowKind::DropLoadedCell,
        &types
    ));
}

#[test]
fn scaled_shifts_preserve_the_byte_displacement_during_alias_and_summary_translation() {
    use super::model::ResourceLocal;
    use super::raw_cell_value_flow_alias::place_with_canonical_symbolic_offsets;
    use super::summary_projection::{
        instantiate_summary_suffix_with_types, resource_offset_from_symbolic_shift,
        summary_projection_for_params, SummaryOffset, SummaryPlace, SummaryProjection,
    };

    let types = TypeCtx::new();
    let ty = types.i32();
    let index = Place::local("index".into(), ty);
    let scaled = Place::local("scaled".into(), ty);
    let params = [ResourceLocal {
        name: "index".into(),
        ty,
        mutable: false,
        place: index.clone(),
    }];
    let projection = |value: &Place, scale, offset| {
        PlaceProjection::StorageOffset(resource_offset_from_symbolic_shift(
            value.clone(), scale, offset,
        ))
    };
    let summary = |scale, offset| {
        SummaryProjection::StorageOffset(SummaryOffset::ScaledOffset {
            place: Box::new(SummaryPlace { parameter_index: 0, suffix: vec![], ty }),
            scale,
            offset,
        })
    };
    for from_type_size in [false, true] {
        let mut aliases = RawCellAddressAliases::default();
        if from_type_size {
            aliases.add_i32_type_size_scale(&index, &scaled, ty);
        } else {
            aliases.add_i32_scale(&index, &scaled, 4);
        }
        let summarize = |offset| {
            summary_projection_for_params(
                &params, Some(&types), Some(&aliases), &projection(&scaled, 2, offset),
            )
        };
        let instantiate = |offset| {
            instantiate_summary_suffix_with_types(
                &types, core::slice::from_ref(&scaled), Some(&aliases), ty, &[summary(2, offset)], ty,
            )
        };
        for sign in [-1, 1] {
            // 2 × (4i ± 4) = 8 × (i ± 1)。2 × (4i ± 1) には整数の添字差がない。
            assert_eq!(summarize(4 * sign), Some(summary(8, sign)));
            assert_eq!(summarize(sign), None);
            let aligned = projection(&index, 8, sign);
            let unaligned = projection(&scaled, 2, sign);
            assert_eq!(instantiate(4 * sign), Some(vec![aligned.clone()]));
            assert_eq!(instantiate(sign), Some(vec![unaligned.clone()]));
            if !from_type_size {
                let address = |step| Place::local("data".into(), ty).with_projection(step, ty);
                let normalize = |offset| {
                    place_with_canonical_symbolic_offsets(
                        &address(projection(&scaled, 2, offset)), &aliases,
                    )
                };
                assert_eq!(normalize(4 * sign), address(aligned));
                assert_eq!(normalize(sign), address(unaligned));
            }
        }
    }
}

#[test]
fn scaled_shifts_accumulate_in_bytes_and_reject_negative_or_overflowing_terms() {
    use super::cell_state_raw_range_offset::NormalizedRawOffset;
    use super::summary_projection::{
        resource_offset_from_shifted_scaled_i32, resource_offset_from_symbolic_shift,
    };

    let index = Place::local("index".into(), TypeCtx::new().i32());
    let normalize = |prefix, scale, offset| {
        let term = resource_offset_from_symbolic_shift(index.clone(), scale, offset);
        NormalizedRawOffset::from_suffix(&[
            PlaceProjection::StorageOffset(ResourceOffset::Known(prefix)),
            PlaceProjection::StorageOffset(term),
            PlaceProjection::StorageOffset(ResourceOffset::Known(1)),
        ])
    };
    let Some(NormalizedRawOffset::ScaledSymbolic { place, scale, known }) = normalize(3, 4, 2)
    else {
        panic!("expected a scaled index and a byte offset");
    };
    assert_eq!(place, index);
    assert_eq!(scale, 4);
    assert_eq!(known, 12);
    assert_eq!(
        resource_offset_from_shifted_scaled_i32(5, 2, 4),
        Some(ResourceOffset::Known(5 * scale + known - 3 - 1)),
    );
    assert_eq!(normalize(3, 4, -1), None);
    assert_eq!(normalize(0, usize::MAX / 2 + 1, 2), None);
    assert_eq!(normalize(usize::MAX - 4, 4, 1), None);
}

fn non_copy_type_context() -> (TypeCtx, crate::types::TypeId) {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    let owned_ty = types.register_named(
        String::from("Owned"),
        TypeKind::Struct {
            name: String::from("Owned"),
            type_params: vec![],
            fields: vec![],
            field_names: vec![],
        },
    );
    (types, owned_ty)
}

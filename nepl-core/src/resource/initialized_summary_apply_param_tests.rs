extern crate alloc;

use alloc::boxed::Box;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use crate::types::TypeCtx;

use super::cell_state::CellTable;
use super::cell_state_raw_range::InitializedRawRangeUnit;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_summary::{
    RawCellInitializationFunctionSummary, RawCellInitializationParamCell,
};
use super::initialized_summary_apply_param::apply_param_initialization_summary;
use super::initialized_summary_byte_range_model::{
    RawCellInitializationParamByteRange, RawCellInitializationParamCount,
};
use super::model::{CellState, Place, PlaceProjection, ResourceOffset};
use super::summary_projection::{SummaryOffset, SummaryPlace, SummaryProjection};

#[test]
fn an_address_view_does_not_shadow_the_numeric_offset_of_an_index() {
    use super::model::ResourceLocal;
    use super::summary_projection::summary_projection_for_params;

    let types = TypeCtx::new();
    let ty = types.i32();
    let index = Place::local("index".to_string(), ty);
    let shifted = Place::local("shifted".to_string(), ty);
    let params = [ResourceLocal {
        name: "index".to_string(), ty, mutable: false, place: index.clone(),
    }];
    let view = index.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(4)), ty,
    );
    let project = |aliases: &RawCellAddressAliases, place: &Place| {
        let step = PlaceProjection::StorageOffset(ResourceOffset::Symbolic {
            place: Box::new(place.clone()),
        });
        summary_projection_for_params(&params, Some(&types), Some(aliases), &step)
    };

    let mut facts = RawCellAddressAliases::default();
    facts.add_i32_offset(&index, &shifted, 4);
    facts.attach_offset_view(&view, &shifted);
    assert_eq!(project(&facts, &shifted), Some(SummaryProjection::StorageOffset(
        SummaryOffset::Offset {
            place: Box::new(SummaryPlace { parameter_index: 0, suffix: vec![], ty }),
            offset: 4,
        },
    )));

    let mut bare = RawCellAddressAliases::default();
    bare.attach_offset_view(&view, &shifted);
    assert_eq!(project(&bare, &shifted), None);
    let load = view.with_projection(PlaceProjection::Deref, ty);
    assert_eq!(project(&bare, &load), Some(SummaryProjection::StorageOffset(
        SummaryOffset::Symbolic {
            place: Box::new(SummaryPlace {
                parameter_index: 0,
                suffix: vec![
                    SummaryProjection::StorageOffset(SummaryOffset::Known(4)),
                    SummaryProjection::Deref,
                ],
                ty,
            }),
        },
    )));
}

#[test]
fn param_cell_summary_instantiates_symbolic_offset_with_caller_argument() {
    let types = TypeCtx::new();
    let i32_ty = types.i32();
    let storage = Place::local("caller_storage".to_string(), i32_ty);
    let index = Place::local("caller_index".to_string(), i32_ty);
    let summary = summary_with_param_cell(RawCellInitializationParamCell {
        param_index: 0,
        suffix: scaled_cell_suffix(i32_ty, 1),
        ty: i32_ty,
        holds_raw_address: false,
    });
    let mut cells = CellTable::default();
    let mut raw_aliases = RawCellAddressAliases::default();

    apply_param_initialization_summary(
        &types,
        &mut cells,
        &mut raw_aliases,
        &[storage.clone(), index.clone()],
        &[],
        &summary,
    );

    let expected = storage
        .with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::ScaledSymbolic {
                place: Box::new(index),
                scale: 4,
            }),
            i32_ty,
        )
        .with_projection(PlaceProjection::Deref, i32_ty);
    assert_eq!(
        cells.availability_state(&expected),
        CellState::Initialized(i32_ty)
    );
}

#[test]
fn a_borrowed_argument_writes_through_the_reference_at_the_callers_index() {
    let mut types = TypeCtx::new();
    let ty = types.i32();
    let reference_ty = types.reference(ty, false);
    let storage = Place::local("storage".to_string(), ty);
    let reference = Place::local("borrow".to_string(), reference_ty);
    let borrowed = reference.clone().with_projection(PlaceProjection::Deref, ty);
    let index = Place::local("index".to_string(), ty);
    let mut aliases = RawCellAddressAliases::default();
    aliases.copy_explicit_raw_address_alias(&storage, &borrowed);
    aliases.set_i32_value(&index, 3);
    let mut suffix = vec![SummaryProjection::Deref];
    suffix.extend(scaled_cell_suffix(ty, 1));
    let summary = summary_with_param_cell(RawCellInitializationParamCell {
        param_index: 0,
        suffix,
        ty,
        holds_raw_address: false,
    });
    let mut cells = CellTable::default();
    apply_param_initialization_summary(
        &types, &mut cells, &mut aliases, &[reference, index], &[], &summary,
    );
    let at = |offset| storage.clone()
        .with_projection(PlaceProjection::StorageOffset(ResourceOffset::Known(offset)), ty)
        .with_projection(PlaceProjection::Deref, ty);
    assert_eq!(cells.availability_state(&at(12)), CellState::Initialized(ty));
    assert_eq!(cells.availability_state(&at(8)), CellState::Uninit);
}

#[test]
fn param_byte_range_summary_instantiates_symbolic_address_offset_with_caller_argument() {
    let types = TypeCtx::new();
    let i32_ty = types.i32();
    let storage = Place::local("caller_storage".to_string(), i32_ty);
    let index = Place::local("caller_index".to_string(), i32_ty);
    let summary = summary_with_param_byte_range(RawCellInitializationParamByteRange {
        address_param_index: 0,
        address_suffix: scaled_address_suffix(i32_ty, 1),
        address_ty: i32_ty,
        count: RawCellInitializationParamCount::KnownI32 {
            value: 4,
            ty: i32_ty,
        },
        unit: InitializedRawRangeUnit::Bytes,
        ty: i32_ty,
    });
    let mut cells = CellTable::default();
    let mut raw_aliases = RawCellAddressAliases::default();

    apply_param_initialization_summary(
        &types,
        &mut cells,
        &mut raw_aliases,
        &[storage.clone(), index.clone()],
        &[],
        &summary,
    );

    let expected_address = storage.with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::ScaledSymbolic {
            place: Box::new(index),
            scale: 4,
        }),
        i32_ty,
    );
    assert!(cells.raw_cell_initialized_by_byte_range(
        &expected_address,
        i32_ty,
        &raw_aliases,
        &types
    ));
}

#[test]
fn param_cell_summary_instantiates_template_value_type_with_call_type_argument() {
    let mut types = TypeCtx::new();
    let generic_ty = types.fresh_var(Some("T".to_string()));
    let i32_ty = types.i32();
    let storage = Place::local("caller_storage".to_string(), i32_ty);
    let index = Place::local("caller_index".to_string(), i32_ty);
    let mut summary = summary_with_param_cell(RawCellInitializationParamCell {
        param_index: 0,
        suffix: scaled_cell_suffix(i32_ty, 1),
        ty: generic_ty,
        holds_raw_address: false,
    });
    summary.type_params.push(generic_ty);
    let mut cells = CellTable::default();
    let mut raw_aliases = RawCellAddressAliases::default();

    apply_param_initialization_summary(
        &types,
        &mut cells,
        &mut raw_aliases,
        &[storage.clone(), index.clone()],
        &[i32_ty],
        &summary,
    );

    let expected = storage
        .with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::ScaledSymbolic {
                place: Box::new(index),
                scale: 4,
            }),
            i32_ty,
        )
        .with_projection(PlaceProjection::Deref, i32_ty);
    assert_eq!(
        cells.availability_state(&expected),
        CellState::Initialized(i32_ty)
    );
}

#[test]
fn projected_range_uses_the_address_alias_and_preserves_its_extent() {
    let mut types = TypeCtx::new();
    let ty = types.i32();
    let pair = types.tuple(vec![ty, ty]);
    let ptr = Place::local("typed".to_string(), pair);
    let address = Place::local("original".to_string(), ty);
    let first = ptr.clone().with_projection(
        PlaceProjection::TupleField { index: 0, offset_bytes: 0 },
        ty,
    );
    let other = ptr.clone().with_projection(
        PlaceProjection::TupleField { index: 1, offset_bytes: 4 },
        ty,
    );
    let next = address.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(4)),
        ty,
    );
    let mut raw_aliases = RawCellAddressAliases::default();
    raw_aliases.mark(&address);
    raw_aliases.copy_alias_if_tracked(&address, &first);
    for count in [0, 1] {
        let mut cells = CellTable::default();
        let summary = summary_with_param_byte_range(RawCellInitializationParamByteRange {
            address_param_index: 0,
            address_suffix: vec![SummaryProjection::TupleField { index: 0, offset_bytes: 0 }],
            address_ty: ty,
            count: RawCellInitializationParamCount::KnownI32 { value: count, ty },
            unit: InitializedRawRangeUnit::Elements { stride: 4 },
            ty,
        });
        apply_param_initialization_summary(
            &types,
            &mut cells,
            &mut raw_aliases,
            core::slice::from_ref(&ptr),
            &[],
            &summary,
        );
        assert_eq!(
            cells.raw_cell_initialized_by_byte_range(&address, ty, &raw_aliases, &types),
            count == 1
        );
        assert!(!cells.raw_cell_initialized_by_byte_range(&other, ty, &raw_aliases, &types));
        assert!(!cells.raw_cell_initialized_by_byte_range(&next, ty, &raw_aliases, &types));
    }
}

#[test]
fn a_variant_initializes_the_index_passed_before_the_match() {
    use super::initialized_summary_byte_range_model::RawCellInitializationVariantParamByteRange;
    use super::initialized_summary_variant_model::RawCellInitializationVariantParamCell;
    use super::initialized_variant::PendingVariantRawCellInitializations;
    use super::model::ResourceMatchPattern;

    let types = TypeCtx::new();
    let ty = types.i32();
    let storage = Place::local("storage".to_string(), ty);
    let index = Place::local("index".to_string(), ty);
    let result = Place::local("result".to_string(), ty);
    let mut aliases = RawCellAddressAliases::default();
    aliases.set_i32_value(&index, 3);
    let mut summary = empty_summary();
    summary.variant_param_cells.push(RawCellInitializationVariantParamCell {
        variant: "Ok".to_string(),
        param_index: 0,
        suffix: scaled_cell_suffix(ty, 1),
        ty,
        holds_raw_address: false,
    });
    summary.variant_param_byte_ranges.push(RawCellInitializationVariantParamByteRange {
        variant: "Ok".to_string(),
        address_param_index: 0,
        address_suffix: scaled_address_suffix(ty, 1),
        address_ty: ty,
        count: RawCellInitializationParamCount::KnownI32 { value: 4, ty },
        unit: InitializedRawRangeUnit::Bytes,
        ty,
    });
    let mut pending = PendingVariantRawCellInitializations::default();
    pending.record_call(
        &types, &aliases, &result, &[storage.clone(), index.clone()], &[], &summary, None,
    );
    aliases.clear_scalar_facts(&index);
    aliases.set_i32_value(&index, 1);
    for variant in ["Ok", "Err"] {
        let mut cells = CellTable::default();
        pending.apply_match_arm(
            &types,
            &mut cells,
            &mut aliases,
            &result,
            &ResourceMatchPattern::Variant(variant.to_string()),
        );
        for offset in [4, 12] {
            let address = storage.clone().with_projection(
                PlaceProjection::StorageOffset(ResourceOffset::Known(offset)), ty,
            );
            let cell = address.clone().with_projection(PlaceProjection::Deref, ty);
            let initialized = variant == "Ok" && offset == 12;
            assert_eq!(
                cells.availability_state(&cell) == CellState::Initialized(ty),
                initialized
            );
            assert_eq!(
                cells.raw_cell_initialized_by_byte_range(&address, ty, &aliases, &types),
                initialized
            );
        }
    }
}

fn summary_with_param_cell(
    cell: RawCellInitializationParamCell,
) -> RawCellInitializationFunctionSummary {
    let mut summary = empty_summary();
    summary.param_cells.push(cell);
    summary
}

fn summary_with_param_byte_range(
    range: RawCellInitializationParamByteRange,
) -> RawCellInitializationFunctionSummary {
    let mut summary = empty_summary();
    summary.param_byte_ranges.push(range);
    summary
}

fn empty_summary() -> RawCellInitializationFunctionSummary {
    RawCellInitializationFunctionSummary {
        function: "test_summary".to_string(),
        type_params: vec![],
        return_cells: vec![],
        return_byte_ranges: vec![],
        param_cells: vec![],
        param_byte_ranges: vec![],
        param_release_requirements: vec![],
        variant_param_cells: vec![],
        variant_param_byte_ranges: vec![],
        variant_required_param_cells: vec![],
        variant_conditions: vec![],
    }
}

fn scaled_cell_suffix(ty: crate::types::TypeId, index_param: usize) -> Vec<SummaryProjection> {
    let mut suffix = scaled_address_suffix(ty, index_param);
    suffix.push(SummaryProjection::Deref);
    suffix
}

fn scaled_address_suffix(ty: crate::types::TypeId, index_param: usize) -> Vec<SummaryProjection> {
    vec![SummaryProjection::StorageOffset(
        SummaryOffset::ScaledSymbolic {
            place: Box::new(SummaryPlace {
                parameter_index: index_param,
                suffix: vec![],
                ty,
            }),
            scale: 4,
        },
    )]
}

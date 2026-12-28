use alloc::{string::ToString, vec};

use crate::source_map::CompilerMemoryType;
use crate::types::{TypeCtx, TypeKind};

use super::initialized_summary_seed::summary_input_type_may_seed_raw_address_alias;

#[test]
fn summary_seed_excludes_string_views_and_plain_aggregates() {
    let mut types = TypeCtx::new();
    let str_ty = types.str();
    let i32_ty = types.i32();
    let plain_view = types.register_named(
        "DocumentView".to_string(),
        TypeKind::Struct {
            name: "DocumentView".to_string(),
            type_params: vec![],
            fields: vec![str_ty, i32_ty],
            field_names: vec!["source".to_string(), "offset".to_string()],
        },
    );

    assert!(!summary_input_type_may_seed_raw_address_alias(
        &types, str_ty
    ));
    assert!(!summary_input_type_may_seed_raw_address_alias(
        &types, plain_view
    ));
}

#[test]
fn summary_seed_keeps_raw_i32_and_registered_memory_carriers() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let mem_ptr = types.register_named(
        "MemPtr".to_string(),
        TypeKind::Struct {
            name: "MemPtr".to_string(),
            type_params: vec![],
            fields: vec![i32_ty],
            field_names: vec!["raw".to_string()],
        },
    );
    types.mark_compiler_memory_type(mem_ptr, CompilerMemoryType::RawPointer);
    let region_token = types.register_named(
        "RegionToken".to_string(),
        TypeKind::Struct {
            name: "RegionToken".to_string(),
            type_params: vec![],
            fields: vec![i32_ty, i32_ty],
            field_names: vec!["raw".to_string(), "size".to_string()],
        },
    );
    types.mark_compiler_memory_type(region_token, CompilerMemoryType::OwnerToken);
    let carrier = types.register_named(
        "PointerCarrier".to_string(),
        TypeKind::Struct {
            name: "PointerCarrier".to_string(),
            type_params: vec![],
            fields: vec![mem_ptr],
            field_names: vec!["ptr".to_string()],
        },
    );

    assert!(summary_input_type_may_seed_raw_address_alias(
        &types, i32_ty
    ));
    assert!(summary_input_type_may_seed_raw_address_alias(
        &types, mem_ptr
    ));
    assert!(summary_input_type_may_seed_raw_address_alias(
        &types,
        region_token
    ));
    assert!(summary_input_type_may_seed_raw_address_alias(
        &types, carrier
    ));
}

#[test]
fn string_input_establishes_a_byte_count_without_writing_its_own_storage() {
    use super::cell_state::CellTable;
    use super::cell_state_raw_range::InitializedRawRangeUnit;
    use super::initialized_alias::RawCellAddressAliases;
    use super::initialized_summary_byte_range_model::RawCellInitializationParamCount;
    use super::initialized_summary_param_byte_ranges::collect_param_initialized_raw_byte_ranges;
    use super::initialized_summary_param_cells::collect_param_initialized_raw_cells;
    use super::initialized_summary_seed::seed_summary_input_place;
    use super::model::{Place, ResourceLocal};
    use super::place_utils::{raw_memory_cell_place, reference_target_place};
    use super::summary_projection::SummaryProjection::Deref;

    let mut types = TypeCtx::new();
    let str_ty = types.str();
    let reference = types.reference(str_ty, false);
    for borrowed in [false, true] {
        let local = |name: &str, ty| ResourceLocal {
            name: name.to_string(),
            ty,
            mutable: false,
            place: Place::local(name.to_string(), ty),
        };
        let params = [
            local("text", if borrowed { reference } else { str_ty }),
            local("dst", types.i32()),
        ];
        let mut cells = CellTable::default();
        let mut aliases = RawCellAddressAliases::default();
        for param in &params {
            seed_summary_input_place(&types, &mut cells, &mut aliases, &param.place);
        }
        let text = if borrowed {
            let target = reference_target_place(&params[0].place, str_ty);
            seed_summary_input_place(&types, &mut cells, &mut aliases, &target);
            target
        } else {
            params[0].place.clone()
        };
        let header = raw_memory_cell_place(&text, types.i32());
        cells.add_initialized_raw_byte_range(
            &params[1].place, &header, InitializedRawRangeUnit::Bytes, types.u8(),
        );
        let mut writes = vec![];
        let mut ranges = vec![];
        collect_param_initialized_raw_cells(&mut writes, &types, &cells, &aliases, &params);
        collect_param_initialized_raw_byte_ranges(&mut ranges, &types, &cells, &aliases, &params);
        let suffix = if borrowed { vec![Deref, Deref] } else { vec![Deref] };
        assert!(!writes.iter().any(|cell| cell.param_index == 0), "{writes:?}");
        assert_eq!(ranges.len(), 1, "{ranges:?}");
        assert_eq!(ranges[0].address_param_index, 1);
        assert_eq!(ranges[0].count, RawCellInitializationParamCount::ParamProjection {
            param_index: 0, suffix, ty: types.i32(),
        });
    }
}

#[test]
fn shared_parameters_do_not_publish_the_borrowed_value_as_a_store() {
    use super::cell_state::CellTable;
    use super::initialized_alias::RawCellAddressAliases;
    use super::initialized_summary_param_cells::collect_param_initialized_raw_cells;
    use super::initialized_summary_seed::seed_summary_input_place;
    use super::model::{Place, ResourceLocal};
    use super::place_utils::{raw_memory_cell_place, reference_target_place};
    use super::summary_projection::SummaryProjection::Deref;
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    for mutable in [false, true] {
        let reference = types.reference(i32_ty, mutable);
        let param = ResourceLocal {
            name: "address".to_string(),
            ty: reference,
            place: Place::local("address".to_string(), reference),
            mutable: false,
        };
        let mut cells = CellTable::default();
        let mut aliases = RawCellAddressAliases::default();
        let borrowed = reference_target_place(&param.place, i32_ty);
        seed_summary_input_place(&types, &mut cells, &mut aliases, &param.place);
        seed_summary_input_place(&types, &mut cells, &mut aliases, &borrowed);
        cells.mark_initialized(&raw_memory_cell_place(&borrowed, types.u8()));
        let mut writes = vec![];
        collect_param_initialized_raw_cells(&mut writes, &types, &cells, &aliases, &[param]);
        assert_eq!(writes.iter().any(|cell| cell.suffix == [Deref]), mutable, "{writes:?}");
        assert!(writes.iter().any(|cell| cell.suffix == [Deref, Deref]), "{writes:?}");
    }
}

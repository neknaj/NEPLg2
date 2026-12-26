use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;

use crate::types::{TypeCtx, TypeId, TypeKind};

use super::cell_state::{raw_cell_address_prefix, CellTable};
use super::cell_state_raw_range::InitializedRawRangeUnit;
use super::model::{CellState, Place, PlaceProjection, ResourceId, ResourceOffset};
use super::place_utils::{raw_memory_cell_place, raw_memory_unknown_offset_cell_place};

fn symbolic_cell(base: &Place, id: usize, ty: TypeId) -> Place {
    let offset = Place::temporary(ResourceId(id), ty);
    raw_memory_cell_place(
        &base.clone().with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Symbolic {
                place: Box::new(offset),
            }),
            ty,
        ),
        ty,
    )
}

fn non_copy_owned_type(types: &mut TypeCtx) -> TypeId {
    types.register_named(
        String::from("Owned"),
        TypeKind::Struct {
            name: String::from("Owned"),
            type_params: vec![],
            fields: vec![],
            field_names: vec![],
        },
    )
}

#[test]
fn availability_state_prefers_non_initialized_ancestor_over_exact_initialized_field() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    let i32_ty = types.i32();
    let aggregate = Place::local(String::from("aggregate"), i32_ty);
    let field = aggregate.clone().with_projection(
        PlaceProjection::Field {
            index: 0,
            offset_bytes: 0,
        },
        i32_ty,
    );
    let mut cells = CellTable::default();

    cells.mark_initialized(&field);
    cells.set_state(&aggregate, CellState::Moved);

    assert_eq!(
        cells.availability_state_with_types(&types, &field),
        CellState::Moved
    );
}

#[test]
fn merge_paths_preserves_first_seen_place_order_and_state_join() {
    let ty = TypeId(1);
    let first = Place::local(String::from("first"), ty);
    let second = Place::local(String::from("second"), ty);
    let third = Place::local(String::from("third"), ty);
    let mut left = CellTable::default();
    left.mark_initialized(&first);
    left.set_state(&second, CellState::Moved);
    let mut right = CellTable::default();
    right.mark_initialized(&second);
    right.mark_initialized(&third);

    let merged = CellTable::merge_paths(&[left, right]);
    let entries = merged.entries();

    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].place, first);
    assert_eq!(entries[1].place, second);
    assert_eq!(entries[2].place, third);
    assert_eq!(entries[0].state, CellState::MaybeMoved);
    assert_eq!(entries[1].state, CellState::MaybeMoved);
    assert_eq!(entries[2].state, CellState::MaybeMoved);
}

#[test]
fn merge_paths_keeps_hierarchical_availability_semantics() {
    let ty = TypeId(1);
    let aggregate = Place::local(String::from("aggregate"), ty);
    let field = aggregate.clone().with_projection(
        PlaceProjection::Field {
            index: 0,
            offset_bytes: 0,
        },
        ty,
    );
    let mut moved_parent = CellTable::default();
    moved_parent.mark_initialized(&field);
    moved_parent.set_state(&aggregate, CellState::Moved);
    let mut initialized_field = CellTable::default();
    initialized_field.mark_initialized(&field);

    let merged = CellTable::merge_paths(&[moved_parent, initialized_field]);

    assert_eq!(merged.availability_state(&field), CellState::MaybeMoved);
}

#[test]
fn merge_paths_projects_initialized_parent_to_child_entry() {
    let ty = TypeId(1);
    let aggregate = Place::local(String::from("aggregate"), ty);
    let field = aggregate.clone().with_projection(
        PlaceProjection::Field {
            index: 0,
            offset_bytes: 0,
        },
        ty,
    );
    let mut initialized_parent = CellTable::default();
    initialized_parent.mark_initialized(&aggregate);
    let mut initialized_field = CellTable::default();
    initialized_field.mark_initialized(&field);

    let merged = CellTable::merge_paths(&[initialized_parent, initialized_field]);

    let field_entry = merged
        .entries()
        .iter()
        .find(|entry| entry.place == field)
        .expect("merged field entry");
    assert_eq!(field_entry.state, CellState::Initialized(ty));
    assert_eq!(merged.availability_state(&field), CellState::MaybeMoved);
}

#[test]
fn merge_paths_keeps_non_initialized_descendant_fallback() {
    let ty = TypeId(1);
    let aggregate = Place::local(String::from("aggregate"), ty);
    let field = aggregate.clone().with_projection(
        PlaceProjection::Field {
            index: 0,
            offset_bytes: 0,
        },
        ty,
    );
    let mut moved_field = CellTable::default();
    moved_field.set_state(&field, CellState::Moved);
    let mut initialized_parent = CellTable::default();
    initialized_parent.mark_initialized(&aggregate);

    let merged = CellTable::merge_paths(&[moved_field, initialized_parent]);

    assert_eq!(merged.availability_state(&aggregate), CellState::MaybeMoved);
}

#[test]
fn merge_paths_keeps_raw_cell_and_external_fallbacks() {
    let ty = TypeId(1);
    let address = Place::local(String::from("buffer"), ty);
    let unknown_cell = raw_memory_unknown_offset_cell_place(&address, ty);
    let concrete_cell = symbolic_cell(&address, 0, ty);
    let mut moved_unknown = CellTable::default();
    moved_unknown.set_state(&unknown_cell, CellState::Moved);
    let mut initialized_concrete = CellTable::default();
    initialized_concrete.mark_initialized(&concrete_cell);

    let merged_raw = CellTable::merge_paths(&[moved_unknown, initialized_concrete]);

    assert_eq!(
        merged_raw.availability_state(&concrete_cell),
        CellState::MaybeMoved
    );

    let mut external = CellTable::default();
    external.mark_external_raw_storage_root(&address);
    let mut tracked = CellTable::default();
    tracked.mark_initialized(&concrete_cell);

    let merged_external = CellTable::merge_paths(&[external, tracked]);

    assert_eq!(
        merged_external.availability_state(&concrete_cell),
        CellState::Initialized(ty)
    );
}

#[test]
fn copy_store_preserves_unknown_offset_initialized_copy_fact() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    let i32_ty = types.i32();
    let base = Place::local(String::from("pref"), i32_ty);
    let mut cells = CellTable::default();

    cells.mark_initialized(&raw_memory_unknown_offset_cell_place(&base, i32_ty));
    let stored = symbolic_cell(&base, 0, i32_ty);
    let stored_address = raw_cell_address_prefix(&stored).expect("raw cell address");
    cells.clear_raw_cells_overwritten_by_store(&stored_address, i32_ty, &types);
    cells.mark_initialized(&stored);

    let loaded = symbolic_cell(&base, 1, i32_ty);
    assert_eq!(
        cells.availability_state_with_types(&types, &loaded),
        CellState::Initialized(i32_ty)
    );
}

#[test]
fn an_integer_constant_does_not_initialize_the_memory_at_that_address() {
    let types = TypeCtx::new();
    let address = Place::i32_constant(4, types.i32());
    assert!(!super::place_utils::should_track(&address));
    let cell = raw_memory_cell_place(&address, types.i32());
    assert!(super::place_utils::should_track(&cell));
    assert_eq!(
        CellTable::default().availability_state_with_types(&types, &cell),
        CellState::Uninit
    );
}

#[test]
fn moving_a_word_invalidates_only_overlapping_cells_in_either_order() {
    let mut types = TypeCtx::new();
    let ty = types.register_named(
        String::from("Word"),
        TypeKind::Struct {
            name: String::from("Word"),
            type_params: vec![],
            fields: vec![types.i32()],
            field_names: vec![String::from("value")],
        },
    );
    let base = Place::local(String::from("buf"), types.i32());
    for (left, right, intersects) in [
        (0, 2, true),
        (2, 0, true),
        (0, 4, false),
        (4, 0, false),
        (4, 7, true),
        (7, 4, true),
        (4, 8, false),
        (8, 4, false),
    ] {
        let address = |offset| {
            if offset == 0 {
                base.clone()
            } else {
                base.clone().with_projection(
                    PlaceProjection::StorageOffset(ResourceOffset::Known(offset)),
                    types.i32(),
                )
            }
        };
        let mut cells = CellTable::default();
        let stored = raw_memory_cell_place(&address(left), ty);
        cells.mark_initialized(&stored);
        let moved = address(right);
        assert_eq!(
            !cells
                .live_non_copy_raw_cells_at(&moved, Some(ty), &types)
                .is_empty(),
            intersects
        );
        let mut overwritten = cells.clone();
        overwritten.clear_raw_cells_overwritten_by_store(&moved, ty, &types);
        assert_eq!(overwritten.entries().is_empty(), intersects);
        cells.mark_raw_cell_moved(&moved, ty, &types);
        let state = cells.availability_state_with_types(&types, &stored);
        assert_eq!(matches!(state, CellState::Initialized(_)), !intersects);
        assert_eq!(
            cells.availability_state_with_types(&types, &raw_memory_cell_place(&moved, ty)),
            CellState::Moved
        );
    }
}

#[test]
fn aliasing_a_storage_address_does_not_make_the_stored_number_a_pointer() {
    use super::initialized_alias::RawCellAddressAliases;
    let ty = TypeCtx::new().i32();
    let address = Place::local(String::from("header"), ty);
    let alias = Place::local(String::from("alias"), ty);
    let data = Place::local(String::from("data"), ty);
    let mut aliases = RawCellAddressAliases::default();
    aliases.mark(&address);
    aliases.copy_alias_if_tracked(&address, &alias);
    let cell = raw_memory_cell_place(&alias, ty);
    assert!(!aliases.value_is_known_raw_address(&cell));
    aliases.mark(&data);
    aliases.copy_alias_if_tracked(&data, &raw_memory_cell_place(&address, ty));
    assert!(aliases.value_is_known_raw_address(&cell));
}

#[test]
fn raw_move_clears_overlapping_initialized_raw_byte_range() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    types.register_copy_impl_target(types.u8());
    let owned_ty = non_copy_owned_type(&mut types);
    let i32_ty = types.i32();
    let base = Place::local(String::from("buf"), i32_ty);
    let count = Place::temporary(ResourceId(0), i32_ty);
    let mut cells = CellTable::default();

    cells.mark_initialized_raw_byte_range(
        &base,
        &count,
        InitializedRawRangeUnit::Bytes,
        types.u8(),
    );
    assert_eq!(cells.initialized_raw_byte_ranges().len(), 1);

    cells.mark_raw_cell_moved(&base, owned_ty, &types);

    assert!(cells.initialized_raw_byte_ranges().is_empty());
    assert_eq!(
        cells.availability_state_with_types(&types, &raw_memory_cell_place(&base, owned_ty)),
        CellState::Moved
    );
}

#[test]
fn raw_move_clears_overlapping_initialized_raw_cell_entry() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    let owned_ty = non_copy_owned_type(&mut types);
    let i32_ty = types.i32();
    let base = Place::local(String::from("buf"), i32_ty);
    let aggregate_cell = raw_memory_cell_place(&base, owned_ty);
    let moved_address = base.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(4)),
        i32_ty,
    );
    let moved_cell = raw_memory_cell_place(&moved_address, owned_ty);
    let mut cells = CellTable::default();

    cells.mark_initialized(&aggregate_cell);
    cells.mark_raw_cell_moved(&moved_address, owned_ty, &types);

    assert!(cells.entries().iter().all(|entry| {
        entry.place != aggregate_cell || !matches!(entry.state, CellState::Initialized(_))
    }));
    assert_eq!(
        cells.availability_state_with_types(&types, &moved_cell),
        CellState::Moved
    );
}

#[test]
fn projected_ranges_replace_only_earlier_overlapping_facts_and_are_idempotent() {
    use super::cell_state_raw_range::ProjectedRawByteRanges;
    use super::initialized_alias::RawCellAddressAliases;

    let types = TypeCtx::new();
    let aliases = RawCellAddressAliases::default();
    let data = Place::local(String::from("data"), types.i32());
    let other = Place::local(String::from("other"), types.i32());
    let old_count = Place::temporary(ResourceId(0), types.i32());
    let count = Place::temporary(ResourceId(1), types.i32());
    let mut cells = CellTable::default();
    let bytes = InitializedRawRangeUnit::Bytes;
    for base in [&data, &other] {
        cells.mark_initialized_raw_byte_range(base, &old_count, bytes, types.u8());
    }

    for order in [[types.u8(), types.i32()], [types.i32(), types.u8()]] {
        for _ in 0..2 {
            let mut ranges = ProjectedRawByteRanges::default();
            for ty in [order[0], order[1], order[0]] {
                ranges.push(&data, &count, bytes, ty, &aliases);
            }
            ranges.apply(&mut cells);
            let current = cells.initialized_raw_byte_ranges();
            assert_eq!(current.len(), 3);
            assert!(current
                .iter()
                .any(|r| r.address() == &other && r.count() == &old_count));
            for ty in order {
                assert!(current
                    .iter()
                    .any(|r| r.address() == &data && r.count() == &count && r.ty() == ty));
            }
        }
    }
    cells.mark_initialized_raw_byte_range(&data, &count, bytes, types.u8());
    assert_eq!(cells.initialized_raw_byte_ranges().len(), 2);
}

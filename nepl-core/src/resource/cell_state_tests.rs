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
fn a_shared_reference_never_establishes_a_unique_borrow_of_its_target() {
    use super::model::BorrowKind;

    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    let reference = Place::local(String::from("p"), types.reference(types.i32(), false));
    let target = reference.clone().with_projection(PlaceProjection::Deref, types.i32());
    for explicit in [false, true] {
        let mut cells = CellTable::default();
        cells.mark_initialized(&reference);
        if explicit {
            cells.mark_initialized(&target);
        }
        assert_eq!(
            cells.availability_state_with_types(&types, &target),
            CellState::Initialized(types.i32()),
        );
        assert_eq!(
            cells.availability_state_for_borrow(&types, &target, BorrowKind::Shared),
            CellState::Initialized(types.i32()),
        );
        assert_eq!(
            cells.availability_state_for_borrow(&types, &target, BorrowKind::Unique),
            CellState::Uninit,
        );
    }
}

#[test]
fn shared_reference_projects_only_checked_fields_without_moving_owned_values() {
    use super::model::BorrowKind;

    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    let owned_ty = non_copy_owned_type(&mut types);
    let record = types.register_named(
        String::from("Record"),
        TypeKind::Struct {
            name: String::from("Record"),
            type_params: vec![],
            fields: vec![types.i32(), owned_ty],
            field_names: vec![String::from("value"), String::from("owned")],
        },
    );
    let source = Place::local(String::from("reference"), types.reference(record, false));
    let target = source.clone().with_projection(PlaceProjection::Deref, record);
    let field = |index, offset_bytes, ty| {
        target.clone().with_projection(PlaceProjection::Field { index, offset_bytes }, ty)
    };
    let value = field(0, 0, types.i32());
    let owned = field(1, 4, owned_ty);
    let mut cells = CellTable::default();
    cells.mark_initialized(&source);
    let shared = |place: &Place| cells.availability_state_for_borrow(&types, place, BorrowKind::Shared);
    assert_eq!(shared(&value), CellState::Initialized(types.i32()));
    assert_eq!(shared(&owned), CellState::Initialized(owned_ty));
    assert_eq!(
        cells.availability_state_with_types(&types, &value),
        CellState::Initialized(types.i32()),
    );
    assert_eq!(cells.availability_state_with_types(&types, &owned), CellState::Uninit);
    assert_eq!(
        cells.availability_state_for_borrow(&types, &value, BorrowKind::Unique),
        CellState::Uninit,
    );
    for invalid in [
        field(0, 1, types.i32()),
        field(0, 0, types.u8()),
        field(2, 4, types.i32()),
        raw_memory_cell_place(&value, types.i32()),
        target.clone().with_projection(
            PlaceProjection::TupleField { index: 0, offset_bytes: 0 },
            types.i32(),
        ),
        target.clone().with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Known(0)),
            types.i32(),
        ),
    ] {
        assert_eq!(shared(&invalid), CellState::Uninit, "{invalid:?}");
    }

    for state in [CellState::Uninit, CellState::Moved, CellState::Dropped, CellState::MaybeMoved] {
        let mut bad_field = cells.clone();
        bad_field.set_state(&value, state.clone());
        assert_eq!(
            bad_field.availability_state_for_borrow(&types, &value, BorrowKind::Shared),
            state,
        );
        let mut bad_reference = cells.clone();
        bad_reference.mark_initialized(&target);
        bad_reference.set_state(&source, state.clone());
        assert_eq!(
            bad_reference.availability_state_for_borrow(&types, &value, BorrowKind::Shared),
            state,
        );
    }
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
fn reinitialization_replaces_the_exact_row_and_clears_only_its_projections() {
    let ty = TypeId(1);
    let root = Place::local(String::from("pair"), ty);
    let field = |index| {
        root.clone().with_projection(
            PlaceProjection::Field {
                index,
                offset_bytes: index * 4,
            },
            ty,
        )
    };
    let first = field(0);
    let second = field(1);
    let mut other_view = first.clone();
    other_view.ty = TypeId(2);
    let child = symbolic_cell(&first, 0, ty);
    let mut cells = CellTable::default();
    cells.set_state(&child, CellState::Moved);
    cells.set_state(&first, CellState::Dropped);
    cells.set_state(&second, CellState::Moved);
    cells.set_state(&other_view, CellState::MaybeMoved);
    cells.mark_initialized(&first);

    let entries = cells.entries();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].place, first);
    assert_eq!(entries[0].state, CellState::Initialized(ty));
    assert_eq!(entries[1].place, second);
    assert_eq!(entries[1].state, CellState::Moved);

    let address = Place::i32_constant(4, ty);
    cells.mark_initialized(&raw_memory_cell_place(&address, ty));
    cells.mark_initialized(&address);
    assert_eq!(cells.entries().len(), 2);
}

#[test]
fn merge_keeps_original_ancestor_priority_with_interleaved_roots() {
    let ty = TypeId(1);
    let parent = Place::local(String::from("value"), ty);
    let child = parent.clone().with_projection(
        PlaceProjection::Field {
            index: 0,
            offset_bytes: 0,
        },
        ty,
    );
    let leaf = child.clone().with_projection(
        PlaceProjection::TupleField {
            index: 1,
            offset_bytes: 4,
        },
        ty,
    );
    for (first, second) in [(&child, &parent), (&parent, &child)] {
        let mut left = CellTable::default();
        left.set_state(first, CellState::Moved);
        for id in 0..32 {
            left.set_state(&Place::temporary(ResourceId(id), ty), CellState::Dropped);
        }
        left.set_state(second, CellState::Dropped);
        let mut right = CellTable::default();
        right.set_state(&leaf, CellState::Moved);
        let merged = CellTable::merge_path_refs(&[&left, &right]);
        let last = merged.entries().last().unwrap();
        assert_eq!(last.place, leaf);
        assert_eq!(last.state, CellState::Moved);
    }
}

#[test]
fn merge_preserves_distinct_types_at_the_same_symbolic_address() {
    let base = Place::local(String::from("data"), TypeId(1));
    let first = symbolic_cell(&base, 0, TypeId(1));
    let mut second = first.clone();
    second.ty = TypeId(2);
    let mut left = CellTable::default();
    let mut right = CellTable::default();
    for place in [&first, &second] {
        left.set_state(place, CellState::Initialized(place.ty));
    }
    for place in [&second, &first] {
        right.set_state(place, CellState::Initialized(place.ty));
    }
    let merged = CellTable::merge_path_refs(&[&left, &right]);
    assert_eq!(merged.entries(), left.entries());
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
fn a_missing_write_explains_the_read_without_discharging_a_possible_owner() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    let owned = non_copy_owned_type(&mut types);
    let address = Place::local(String::from("first"), types.i32());
    let target = Place::local(String::from("next"), types.i32());
    for ty in [types.i32(), owned] {
        let cell = raw_memory_cell_place(&address, ty);
        let moved = raw_memory_cell_place(&target, ty);
        let mut initialized = CellTable::default();
        initialized.mark_initialized(&cell);
        let empty = CellTable::default();
        for paths in [[&initialized, &empty], [&empty, &initialized]] {
            let partial = CellTable::merge_path_refs(&paths);
            let mut cells = CellTable::merge_path_refs(&[&partial, &initialized]);
            cells.rekey_raw_cells(&address, &target);
            let state = cells.availability_state(&moved);
            assert_eq!(state, CellState::MaybeMoved);
            assert_eq!(cells.read_failure_state(&moved, state), CellState::Uninit);
            assert_eq!(cells.has_maybe_moved_non_copy_entries(&types), ty == owned);
            let live = cells.live_non_copy_raw_cells_under(&target, &types);
            assert_eq!(live.len(), usize::from(ty == owned));
            if ty == owned {
                assert_eq!(live[0].state, CellState::MaybeMoved);
            }
            cells.mark_initialized(&moved);
            assert_eq!(cells.availability_state(&moved), CellState::Initialized(ty));
            cells.invalidate_possible_raw_cells_under(&target);
            let state = cells.availability_state(&moved);
            assert_eq!(cells.read_failure_state(&moved, state), CellState::MaybeMoved);
        }
    }
}

#[test]
fn a_consumed_or_absent_raw_cell_is_unreadable_and_has_no_remaining_owner() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    let owned = non_copy_owned_type(&mut types);
    let address = Place::local(String::from("first"), types.i32());
    let target = Place::local(String::from("next"), types.i32());
    let cell = raw_memory_cell_place(&address, owned);
    let moved = raw_memory_cell_place(&target, owned);
    let empty = CellTable::default();
    let mut live = CellTable::default();
    live.mark_initialized(&cell);
    let mut external = CellTable::default();
    external.mark_external_raw_storage_root(&address);
    let mut unknown = CellTable::default();
    unknown.set_state(&cell, CellState::MaybeMoved);

    for state in [CellState::Moved, CellState::Dropped] {
        let mut consumed = CellTable::default();
        consumed.set_state(&cell, state);
        for paths in [[&consumed, &empty], [&empty, &consumed]] {
            let closed = CellTable::merge_path_refs(&paths);
            assert_eq!(closed.availability_state(&cell), CellState::MaybeMoved);
            assert_ne!(closed, unknown);
            assert!(closed.live_non_copy_raw_cells_under(&address, &types).is_empty());
            let mut transferred = CellTable::merge_path_refs(&[&closed, &empty]);
            transferred.rekey_raw_cells(&address, &target);
            assert_eq!(transferred.availability_state(&moved), CellState::MaybeMoved);
            assert!(transferred.live_non_copy_raw_cells_under(&target, &types).is_empty());

            // 他の経路で生存する可能性が残れば、破棄義務も残る。
            for other in [&live, &external, &unknown] {
                let joined = CellTable::merge_path_refs(&[&closed, other]);
                assert_eq!(joined.live_non_copy_raw_cells_under(&address, &types).len(), 1);
            }
            transferred.mark_initialized(&moved);
            assert_eq!(transferred.live_non_copy_raw_cells_under(&target, &types).len(), 1);

            let neighbor = symbolic_cell(&address, 1, owned);
            let mut other = CellTable::default();
            other.mark_initialized(&neighbor);
            let joined = CellTable::merge_path_refs(&[&closed, &other]);
            assert!(joined.live_non_copy_raw_cells_under(&address, &types)
                .iter().any(|entry| entry.place == neighbor));
        }
    }
}

#[test]
fn movement_drop_and_alias_invalidation_prevent_a_missing_write_diagnosis() {
    let ty = TypeId(1);
    let address = Place::local(String::from("buffer"), ty);
    let cell = raw_memory_cell_place(&address, ty);
    let mut written = CellTable::default();
    written.mark_initialized(&cell);
    let empty = CellTable::default();
    let partial = CellTable::merge_path_refs(&[&written, &empty]);
    for state in [CellState::Moved, CellState::Dropped, CellState::MaybeMoved] {
        let mut changed = CellTable::default();
        changed.set_state(&cell, state);
        for paths in [[&written, &empty, &changed], [&changed, &empty, &written]] {
            let merged = CellTable::merge_path_refs(&paths);
            let state = merged.availability_state(&cell);
            assert_eq!(merged.read_failure_state(&cell, state), CellState::MaybeMoved);
        }
        let merged = CellTable::merge_path_refs(&[&partial, &changed]);
        let state = merged.availability_state(&cell);
        assert_eq!(merged.read_failure_state(&cell, state), CellState::MaybeMoved);
    }
    let mut invalidated = partial;
    invalidated.invalidate_possible_raw_cells_under(&address);
    let state = invalidated.availability_state(&cell);
    assert_eq!(invalidated.read_failure_state(&cell, state), CellState::MaybeMoved);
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
fn copy_store_preserves_an_unknown_cell_without_proving_a_different_read() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    let i32_ty = types.i32();
    let base = Place::local(String::from("pref"), i32_ty);
    let mut cells = CellTable::default();

    let unknown = raw_memory_unknown_offset_cell_place(&base, i32_ty);
    cells.mark_initialized(&unknown);
    let stored = symbolic_cell(&base, 0, i32_ty);
    let stored_address = raw_cell_address_prefix(&stored).expect("raw cell address");
    cells.clear_raw_cells_overwritten_by_store(&stored_address, i32_ty, &types);
    cells.mark_initialized(&stored);

    let loaded = symbolic_cell(&base, 1, i32_ty);
    assert!(cells.entries().iter().any(|entry| {
        entry.place == unknown && entry.state == CellState::Initialized(i32_ty)
    }));
    assert_eq!(
        cells.availability_state_with_types(&types, &stored),
        CellState::Initialized(i32_ty)
    );
    for query in [&unknown, &loaded] {
        assert_eq!(
            cells.availability_state_with_types(&types, query),
            CellState::Uninit
        );
    }
}

#[test]
fn possible_overlap_invalidates_a_cell_but_does_not_prove_a_load_or_merge() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let base = Place::local(String::from("buf"), ty);
    let first = symbolic_cell(&base, 0, ty);
    let second = symbolic_cell(&base, 1, ty);
    let zero = raw_memory_cell_place(&base, ty);
    let word = raw_memory_cell_place(
        &base.clone().with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Known(4)),
            ty,
        ),
        ty,
    );
    let mut left = CellTable::default();
    left.mark_initialized(&first);
    for other in [&second, &zero, &word] {
        let mut right = CellTable::default();
        right.mark_initialized(other);
        assert_eq!(left.availability_state(other), CellState::Uninit);
        assert_eq!(right.availability_state(&first), CellState::Uninit);
        for paths in [[&left, &right], [&right, &left]] {
            let merged = CellTable::merge_path_refs(&paths);
            assert_eq!(merged.availability_state(&first), CellState::MaybeMoved);
            assert_eq!(merged.availability_state(other), CellState::MaybeMoved);
        }
    }
    let other = raw_cell_address_prefix(&second).expect("symbolic address");
    left.mark_raw_cell_moved(&other, ty, &types);
    assert_eq!(
        left.availability_state_with_types(&types, &first),
        CellState::Moved
    );
}

#[test]
fn initialization_and_transfer_require_the_same_symbolic_position() {
    use super::initialized_alias::RawCellAddressAliases;
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    let ty = types.i32();
    let base = Place::local(String::from("buf"), ty);
    let first = symbolic_cell(&base, 0, ty);
    let start = raw_cell_address_prefix(&first).expect("symbolic address");
    let other = raw_cell_address_prefix(&symbolic_cell(&base, 1, ty)).unwrap();
    let same = start.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(0)),
        ty,
    );
    let target = Place::local(String::from("target"), ty);
    let aliases = RawCellAddressAliases::default();
    let count = Place::i32_constant(4, ty);
    let mut cells = CellTable::default();
    cells.mark_initialized(&first);
    cells.mark_initialized_raw_byte_range(&start, &count, InitializedRawRangeUnit::Bytes, ty);
    for (address, expected) in [(&start, true), (&same, true), (&other, false)] {
        let cell = raw_memory_cell_place(address, ty);
        let state = if expected { CellState::Initialized(ty) } else { CellState::Uninit };
        assert_eq!(cells.availability_state(&cell), state);
        assert_eq!(
            cells.raw_range_initialized_for_count(address, &count, ty, &aliases),
            expected
        );
        let copied = cells.copy_initialized_copy_raw_cells_covered_by_count(
            address, &target, &count, &aliases, &types,
        );
        let ranges = cells.copy_initialized_raw_byte_ranges_for_bulk_copy(
            address, &target, &count, &aliases,
        );
        assert_eq!(copied.len(), expected as usize);
        assert_eq!(ranges.len(), expected as usize);
        let mut rekeyed = cells.clone();
        rekeyed.rekey_raw_cells(address, &target);
        let projected = raw_memory_cell_place(&target, ty);
        assert_eq!(rekeyed.availability_state(&projected), state);
    }
}

#[test]
fn independent_reads_share_an_index_only_while_its_value_is_unchanged() {
    use super::initialized_alias::RawCellAddressAliases;
    let types = TypeCtx::new();
    let ty = types.i32();
    let base = Place::local(String::from("data"), ty);
    let index = Place::local(String::from("index"), ty);
    let stored = symbolic_cell(&base, 0, ty);
    let query = symbolic_cell(&base, 1, ty);
    let start = raw_cell_address_prefix(&stored).unwrap();
    let address = raw_cell_address_prefix(&query).unwrap();
    let mut cells = CellTable::default();
    cells.mark_initialized(&stored);
    cells.mark_initialized_raw_byte_range(
        &start, &Place::i32_constant(4, ty), InitializedRawRangeUnit::Bytes, ty,
    );
    let mut aliases = RawCellAddressAliases::default();
    let check = |aliases: &RawCellAddressAliases, expected| {
        assert_eq!(
            cells.availability_state_with_aliases(&types, &query, Some(aliases))
                == CellState::Initialized(ty),
            expected
        );
        assert_eq!(
            cells.raw_cell_initialized_by_byte_range(&address, ty, aliases, &types),
            expected
        );
    };
    aliases.copy_scalar_facts_if_tracked(&index, &Place::temporary(ResourceId(0), ty));
    check(&aliases, false);
    aliases.copy_scalar_facts_if_tracked(&index, &Place::temporary(ResourceId(1), ty));
    check(&aliases, true);
    aliases.clear_scalar_facts(&index);
    aliases.copy_scalar_facts_if_tracked(&index, &Place::temporary(ResourceId(1), ty));
    check(&aliases, false);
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
fn runtime_initialization_applies_only_outside_tracked_bytes() {
    use super::initialized_alias::RawCellAddressAliases;
    use super::initialized_raw_memory_access::raw_memory_load_reads_zero_initialized_runtime_cell;

    let types = TypeCtx::new();
    let word = types.i32();
    let base = Place::i32_constant(0, word);
    let aliases = RawCellAddressAliases::default();
    let readable = |cells: &CellTable, ty| {
        raw_memory_load_reads_zero_initialized_runtime_cell(cells, &aliases, &base, ty, &types)
    };
    for (offset, readable_word, readable_byte) in [
        (ResourceOffset::Known(0), false, false),
        (ResourceOffset::Known(1), false, true),
        (ResourceOffset::Known(3), false, true),
        (ResourceOffset::Known(4), true, true),
        (ResourceOffset::Unknown, false, false),
    ] {
        let address = base.clone().with_projection(PlaceProjection::StorageOffset(offset), word);
        let mut cells = CellTable::default();
        let stored = raw_memory_cell_place(&address, word);
        cells.set_state(&stored, CellState::Moved);
        assert_eq!(readable(&cells, word), readable_word);
        assert_eq!(readable(&cells, types.u8()), readable_byte);
        cells.mark_initialized(&stored);
        cells.mark_external_raw_storage_root(&stored);
        assert_eq!(readable(&cells, word), readable_word);
        assert_eq!(readable(&cells, types.u8()), readable_byte);
        let nested = raw_memory_cell_place(
            &stored.clone().with_projection(
                PlaceProjection::StorageOffset(ResourceOffset::Known(4)),
                word,
            ),
            word,
        );
        let mut chain = CellTable::default();
        chain.mark_external_raw_storage_root(&nested);
        assert_eq!(readable(&chain, word), readable_word);
        assert_eq!(readable(&chain, types.u8()), readable_byte);
        chain.mark_initialized(&nested);
        assert_eq!(readable(&chain, word), readable_word);
        assert_eq!(readable(&chain, types.u8()), readable_byte);
    }
    let mut owned = CellTable::default();
    owned.mark_owned_raw_storage_root(&base);
    assert!(!readable(&owned, word));
    let mut external = CellTable::default();
    external.mark_external_raw_storage_root(&base);
    assert!(!readable(&external, word));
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
fn raw_range_count_requires_matching_type_address_and_length() {
    use super::initialized_alias::RawCellAddressAliases;
    let types = TypeCtx::new();
    let ty = types.i32();
    let base = Place::local(String::from("buffer"), ty);
    let other = Place::local(String::from("other"), ty);
    let length = Place::local(String::from("length"), ty);
    let requested = Place::temporary(ResourceId(1), ty);
    let mut aliases = RawCellAddressAliases::default();
    let mut cells = CellTable::default();
    let covers = |cells: &CellTable, aliases: &RawCellAddressAliases| {
        cells.raw_range_initialized_for_count(&base, &requested, types.u8(), aliases)
    };
    assert!(!covers(&cells, &aliases));
    cells.mark_initialized_raw_byte_range(&other, &requested, InitializedRawRangeUnit::Bytes, types.u8());
    assert!(!covers(&cells, &aliases));
    cells.mark_initialized_raw_byte_range(&base, &requested, InitializedRawRangeUnit::Bytes, ty);
    assert!(!covers(&cells, &aliases));
    cells.mark_initialized_raw_byte_range(&base, &length, InitializedRawRangeUnit::Bytes, types.u8());
    assert!(!covers(&cells, &aliases));
    aliases.set_i32_value(&length, 8);
    aliases.set_i32_value(&requested, 9);
    assert!(!covers(&cells, &aliases));
    aliases.set_i32_value(&requested, 7);
    assert!(covers(&cells, &aliases));
    assert!(cells.raw_range_initialized_for_count(&base, &length, types.u8(), &aliases));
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
fn a_growth_guard_covers_only_the_count_proved_equal_to_the_old_capacity() {
    use super::initialized_alias::RawCellAddressAliases;
    use super::model::{I32ValueCondition, ResourceI32RelationOp};

    let types = TypeCtx::new();
    let ty = types.i32();
    let owner = Place::local(String::from("owner"), ty);
    let field = |index| owner.clone().with_projection(
        PlaceProjection::Field { index, offset_bytes: 4 * index }, ty,
    );
    let base = field(0);
    let old = field(1);
    let new = Place::local(String::from("new"), ty);
    let cap = Place::local(String::from("capacity"), ty);
    let used = Place::local(String::from("used"), ty);
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_condition(&used, I32ValueCondition::NonNegative);
    aliases.add_i32_relation(&new, ResourceI32RelationOp::Gt, &cap);
    let preserved = |aliases: &RawCellAddressAliases, unit| {
        let mut cells = CellTable::default();
        cells.add_initialized_raw_byte_range(&base, &used, unit, types.u8());
        cells.limit_initialized_raw_prefix(&owner, &base, Some((&old, &new)), aliases, &types);
        cells.initialized_raw_byte_ranges().iter().any(|range| *range.count() == used)
    };
    assert!(!preserved(&aliases, InitializedRawRangeUnit::Bytes));
    aliases.add_i32_relation(&used, ResourceI32RelationOp::Eq, &cap);
    assert!(preserved(&aliases, InitializedRawRangeUnit::Bytes));
    assert!(!preserved(&aliases, InitializedRawRangeUnit::Elements { stride: 4 }));
    aliases.clear(&cap);
    assert!(!preserved(&aliases, InitializedRawRangeUnit::Bytes));
}

#[test]
fn a_symbolic_reallocated_prefix_requires_the_same_bound_and_independent_length() {
    use super::initialized_alias::RawCellAddressAliases;
    use super::model::{I32ValueCondition, ResourceI32RelationOp};

    let types = TypeCtx::new();
    let ty = types.i32();
    let at = |base: &Place, index: usize| base.clone().with_projection(
        PlaceProjection::Field { index, offset_bytes: 4 * index }, ty,
    );
    let owner = Place::local(String::from("source"), ty);
    let result = Place::local(String::from("result"), ty);
    let arguments = Place::local(String::from("arguments"), ty);
    let base = at(&owner, 0);
    let old = at(&owner, 1);
    let new = at(&result, 1);
    let length = at(&arguments, 0);
    let requested = at(&arguments, 1);
    let other = at(&arguments, 2);
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_condition(&length, I32ValueCondition::NonNegative);
    aliases.add_i32_relation(&requested, ResourceI32RelationOp::Ge, &length);
    aliases.copy_scalar_facts_if_tracked(&requested, &new);
    let retain = |aliases: &RawCellAddressAliases, input: &Place, output: &Place| {
        let mut cells = CellTable::default();
        cells.add_initialized_raw_byte_range(
            &base, input, InitializedRawRangeUnit::Bytes, types.u8(),
        );
        cells.limit_initialized_raw_prefix(
            &owner, &base, Some((&old, output)), aliases, &types,
        );
        cells.rekey_raw_cells(&owner, &result);
        cells.initialized_raw_byte_ranges().first().map(|range| range.count().clone())
    };
    assert_eq!(retain(&aliases, &length, &new), Some(length.clone()));
    assert_eq!(retain(&aliases, &length, &other), None);
    aliases.add_i32_condition(&old, I32ValueCondition::NonNegative);
    aliases.add_i32_relation(&new, ResourceI32RelationOp::Ge, &old);
    assert_eq!(retain(&aliases, &old, &new), None);
    aliases.set_i32_value(&old, 2);
    aliases.set_i32_value(&new, 16);
    assert_eq!(
        retain(&aliases, &Place::i32_constant(4, ty), &new),
        Some(Place::i32_constant(2, ty)),
    );
}

#[test]
fn a_bound_count_uses_the_integer_guard_and_a_cell_count_resolves_its_address() {
    use super::cell_state_raw_range::ProjectedRawByteRanges;
    use super::initialized_alias::RawCellAddressAliases;
    use super::model::I32ValueCondition;

    let types = TypeCtx::new();
    let data = Place::local(String::from("data"), types.i32());
    let source = Place::local(String::from("result"), types.i32()).with_projection(
        PlaceProjection::EnumPayload { variant: String::from("Ok") },
        types.i32(),
    );
    let count = Place::local(String::from("count"), types.i32());
    let mut aliases = RawCellAddressAliases::default();
    aliases.record_raw_address_view_origin(&source, &count);
    assert_eq!(aliases.canonicalize(&count), source);
    let mut ranges = ProjectedRawByteRanges::default();
    for ty in [types.u8(), types.i32()] {
        ranges.push(&data, &count, InitializedRawRangeUnit::Bytes, ty, &aliases);
    }
    let mut cells = CellTable::default();
    ranges.apply_counted(&mut cells, &aliases);
    assert!(!cells.raw_cell_initialized_by_byte_range(&data, types.u8(), &aliases, &types));
    aliases.add_i32_condition(&count, I32ValueCondition::Positive);
    assert!(cells.raw_cell_initialized_by_byte_range(&data, types.u8(), &aliases, &types));
    assert!(!cells.raw_cell_initialized_by_byte_range(&data, types.i32(), &aliases, &types));

    let address = Place::temporary(ResourceId(1), types.i32());
    aliases.record_raw_address_view_origin(&source, &address);
    let cell = raw_memory_cell_place(&address, types.i32());
    assert_eq!(aliases.canonicalize_range_count(&cell), raw_memory_cell_place(&source, types.i32()));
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

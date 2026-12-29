use super::*;
use crate::resource::model::ResourceOffset;

fn offset(base: &Place) -> Place {
    base.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(1)),
        base.ty,
    )
}

#[test]
fn a_borrowed_pointer_seeds_the_raw_field_even_without_a_caller_cell() {
    use crate::resource::compiler_memory_place::mem_ptr_raw_field_place;

    let mut types = TypeCtx::new();
    let integer = types.i32();
    let byte = types.u8();
    let parameter = types.fresh_var(Some("T".into()));
    let root = types.register_named(
        "View".into(),
        TypeKind::Struct {
            name: "View".into(),
            type_params: vec![parameter],
            fields: vec![integer],
            field_names: vec!["raw".into()],
        },
    );
    types.mark_compiler_memory_type(root, CompilerMemoryType::RawPointer);
    let pointer = types.apply(root, vec![byte]);
    for mutable in [false, true] {
        let mut cells = CellTable::default();
        let mut aliases = RawCellAddressAliases::default();
        let arg = Place::local("arg".into(), types.reference(pointer, mutable));
        let pointed = reference_target_place(&arg, pointer);
        let raw = mem_ptr_raw_field_place(&types, &pointed, integer);
        seed_summary_input_place(&types, &mut cells, &mut aliases, &arg);
        seed_summary_input_place(&types, &mut cells, &mut aliases, &pointed);
        assert!(address_argument(&types, &cells, &aliases, &raw));
        assert!(address_argument(&types, &cells, &aliases, &offset(&raw)));
    }
}

#[test]
fn a_mark_on_a_displaced_address_survives_copying_and_further_offsets() {
    let types = TypeCtx::new();
    let storage = Place::local("storage".into(), types.i32());
    let view = Place::local("view".into(), types.i32());
    let at_one = offset(&storage);
    let cells = CellTable::default();
    let mut aliases = RawCellAddressAliases::default();
    aliases.mark(&at_one);
    aliases.copy_alias_if_tracked(&at_one, &view);
    assert!(aliases.contains_marked_alias(&view));
    assert!(address_argument(&types, &cells, &aliases, &view));
    assert!(address_argument(&types, &cells, &aliases, &offset(&view)));
    let index = Place::local("index".into(), types.i32());
    assert!(!address_argument(&types, &cells, &aliases, &offset(&index)));
}

#[test]
fn a_storage_field_does_not_turn_the_adjacent_length_into_an_address() {
    let (types, ty, owner) = packet_types();
    let value = Place::local("packet".into(), ty);
    let range = packet_range(&types, &value, owner);
    let mut cells = CellTable::default();
    let mut aliases = RawCellAddressAliases::default();
    cells.mark_initialized(&value);
    cells.mark_owned_raw_storage_root(&range.address);
    aliases.mark(&range.address);
    assert!(address_argument(&types, &cells, &aliases, &range.address));
    assert!(address_argument(
        &types,
        &cells,
        &aliases,
        &offset(&range.address)
    ));
    assert!(!address_argument(&types, &cells, &aliases, &range.count));
    assert!(!address_argument(
        &types,
        &cells,
        &aliases,
        &offset(&range.count)
    ));
}

#[test]
fn a_marked_aggregate_distinguishes_the_owner_token_address_from_a_length() {
    let (types, ty, owner) = packet_types();
    let value = Place::local("packet".into(), ty);
    let range = packet_range(&types, &value, owner);
    let mut cells = CellTable::default();
    let mut aliases = RawCellAddressAliases::default();
    seed_summary_input_place(&types, &mut cells, &mut aliases, &value);
    assert!(owned_raw_field(&types, &value, &range.address));
    assert!(!address_argument(&types, &cells, &aliases, &range.count));
    assert!(address_argument(&types, &cells, &aliases, &range.address));
}

#[test]
fn a_view_tracks_storage_recognized_after_the_offset_was_computed() {
    let types = TypeCtx::new();
    let base = Place::local("base".into(), types.i32());
    let view = Place::local("view".into(), types.i32());
    let mut cells = CellTable::default();
    let mut aliases = RawCellAddressAliases::default();
    aliases.record_raw_address_view_origin(&offset(&base), &view);
    assert!(!address_argument(&types, &cells, &aliases, &view));
    cells.mark_owned_raw_storage_root(&base);
    assert!(aliases
        .raw_address_aliases_for_value(&view)
        .contains(&offset(&base)));
    assert!(address_argument(&types, &cells, &aliases, &view));
    aliases.copy_alias_if_tracked(&Place::local("index".into(), types.i32()), &view);
    assert!(!address_argument(&types, &cells, &aliases, &view));
}

#[test]
fn a_possible_address_remains_conditional_and_can_be_overwritten() {
    let types = TypeCtx::new();
    let base = Place::local("base".into(), types.i32());
    let view = Place::local("view".into(), types.i32());
    let other = Place::local("other".into(), types.i32());
    let mut cells = CellTable::default();
    cells.mark_external_raw_storage_root(&base);
    let mut branch = RawCellAddressAliases::default();
    branch.record_raw_address_view_origin(&offset(&base), &view);
    let mut paths =
        RawCellAddressAliases::merge_initialized_paths(&[branch, RawCellAddressAliases::default()]);
    paths.project_loop_storage(&cells);
    assert!(address_argument(&types, &cells, &paths, &view));
    assert!(!paths.aliases_for(&view).contains(&offset(&base)));
    paths.copy_alias_if_tracked(&view, &other);
    paths.copy_alias_if_tracked(&Place::local("index".into(), types.i32()), &view);
    assert!(!address_argument(&types, &cells, &paths, &view));
    assert!(address_argument(&types, &cells, &paths, &other));
}

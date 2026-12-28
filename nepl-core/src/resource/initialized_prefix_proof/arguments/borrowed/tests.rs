use super::*;
use alloc::vec;
use crate::resource::model::{PlaceProjection, ResourceBlockId, ResourceLocal, ResourceOffset};
use crate::source_map::CompilerMemoryType;
use crate::span::Span;

#[test]
fn a_borrowed_source_needs_a_definite_address_and_a_covered_byte_count() {
    let mut types = TypeCtx::new();
    let byte = types.u8();
    let integer = types.i32();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(byte);
    types.register_copy_impl_target(integer);
    let parameter = types.fresh_var(Some("T".into()));
    let root = types.register_named("Pointer".into(), TypeKind::Struct {
        name: "Pointer".into(),
        type_params: vec![parameter],
        fields: vec![integer],
        field_names: vec!["raw".into()],
    });
    types.mark_compiler_memory_type(root, CompilerMemoryType::RawPointer);
    let ptr = types.apply(root, vec![byte]);
    let reference = types.reference(ptr, false);
    let mutable = types.reference(ptr, true);
    let wide = types.apply(root, vec![integer]);
    let wide_ref = types.reference(wide, false);
    let region_element = types.fresh_var(Some("U".into()));
    let memory = types.register_named("Memory".into(), TypeKind::Struct {
        name: "Memory".into(),
        type_params: vec![region_element],
        fields: vec![integer, integer],
        field_names: vec!["raw".into(), "size".into()],
    });
    types.mark_compiler_memory_type(memory, CompilerMemoryType::OwnerToken);
    let owner_ty = types.apply(memory, vec![byte]);
    assert!(byte_pointer(&types, mutable).is_none());
    assert!(byte_pointer(&types, wide_ref).is_none());
    let local = |name: &str, ty| ResourceLocal {
        name: name.into(), ty, mutable: false, place: Place::local(name.into(), ty),
    };
    let mut function = ResourceFunction {
        name: "copy".into(),
        origin_name: "copy".into(),
        type_params: Vec::new(),
        params: vec![local("src", reference), local("len", integer)],
        result: integer,
        effect: crate::ast::Effect::Pure,
        entry_block: ResourceBlockId(0),
        blocks: Vec::new(),
        span: Span::dummy(),
    };
    let actual = Place::local("view".into(), reference);
    let count = Place::local("size".into(), integer);
    let raw = |place: &Place| {
        mem_ptr_raw_field_place(&types, &reference_target_place(place, ptr), integer)
    };
    let source = Place::local("storage".into(), integer);
    let at = |offset| source.clone().with_projection(PlaceProjection::StorageOffset(offset), integer);
    let mut cells = CellTable::default();
    cells.mark_initialized(&actual);
    cells.mark_initialized(&count);
    cells.add_initialized_raw_byte_range(
        &at(ResourceOffset::Known(4)), &Place::i32_constant(3, integer),
        InitializedRawRangeUnit::Bytes, byte,
    );
    for (offset, length, certain, expected) in [
        (ResourceOffset::Known(4), 3, true, true),
        (ResourceOffset::Known(4), 2, true, true),
        (ResourceOffset::Known(4), 4, true, false),
        (ResourceOffset::Known(4), -1, true, false),
        (ResourceOffset::Known(4), 3, false, false),
        (ResourceOffset::Known(3), 3, true, false),
        (ResourceOffset::Known(5), 3, true, false),
        (ResourceOffset::Unknown, 3, true, false),
    ] {
        let mut aliases = RawCellAddressAliases::default();
        let location = at(offset.clone());
        aliases.mark(&location);
        if certain {
            aliases.copy_alias_if_tracked(&location, &raw(&actual));
        } else {
            aliases.copy_possible_return_aliases(&[(&location, &raw(&actual))]);
        }
        aliases.set_i32_value(&count, length);
        let mut projected = Vec::new();
        project(&types, &function, &cells, &aliases, &[actual.clone(), count.clone()], &mut projected);
        assert_eq!(projected.len(), usize::from(expected), "{offset:?} {length} {certain}");
        if expected {
            assert_eq!(projected[0].address, raw(&function.params[0].place));
            assert_eq!(projected[0].count, function.params[1].place);
            assert_eq!(projected[0].ty, byte);
        }
    }

    // 同じ呼び出しで所有者も消費すると、領域は転送前に解放され得る。
    function.params.push(local("taken", owner_ty));
    let owner = Place::local("allocation".into(), owner_ty);
    let owner_raw = crate::resource::compiler_memory_place::region_token_raw_field_place(
        &types, &owner, integer,
    );
    let location = at(ResourceOffset::Known(4));
    cells.set_state(&owner, CellState::Moved);
    for overlaps in [false, true] {
        let mut aliases = RawCellAddressAliases::default();
        aliases.mark(&location);
        aliases.copy_alias_if_tracked(&location, &raw(&actual));
        if overlaps {
            aliases.copy_alias_if_tracked(&location, &owner_raw);
        } else {
            aliases.mark(&owner_raw);
        }
        aliases.set_i32_value(&count, 3);
        let mut projected = Vec::new();
        project(
            &types, &function, &cells, &aliases,
            &[actual.clone(), count.clone(), owner.clone()], &mut projected,
        );
        assert_eq!(projected.is_empty(), overlaps);
    }
}

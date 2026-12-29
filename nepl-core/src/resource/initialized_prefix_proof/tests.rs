use super::*;
use alloc::vec;
use crate::resource::compiler_memory_place::region_token_raw_field_place;
use crate::resource::model::{CellState, PlaceProjection, ResourceBlockId, ResourceLocal};
use crate::source_map::CompilerMemoryType;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

mod address_argument;

fn packet_types() -> (TypeCtx, TypeId, TypeId) {
    let mut types = TypeCtx::new();
    let integer = types.i32();
    let byte = types.u8();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(integer);
    types.register_copy_impl_target(byte);
    let parameter = types.fresh_var(Some("T".into()));
    let token = types.register_named("Memory".into(), TypeKind::Struct {
        name: "Memory".into(),
        type_params: vec![parameter],
        fields: vec![integer, integer],
        field_names: vec!["raw".into(), "size".into()],
    });
    types.mark_compiler_memory_type(token, CompilerMemoryType::OwnerToken);
    let owner = types.apply(token, vec![byte]);
    let packet = types.register_named("Packet".into(), TypeKind::Struct {
        name: "Packet".into(),
        type_params: Vec::new(),
        fields: vec![owner, integer, integer],
        field_names: vec!["data".into(), "used".into(), "other".into()],
    });
    (types, packet, owner)
}

fn packet_range(types: &TypeCtx, packet: &Place, owner: TypeId) -> InitializedRawByteRange {
    let data = packet.clone().with_projection(
        PlaceProjection::Field { index: 0, offset_bytes: 0 }, owner,
    );
    InitializedRawByteRange {
        address: region_token_raw_field_place(types, &data, types.i32()),
        count: packet.clone().with_projection(
            PlaceProjection::Field { index: 1, offset_bytes: 8 }, types.i32(),
        ),
        unit: InitializedRawRangeUnit::Bytes,
        ty: types.u8(),
    }
}

#[test]
fn an_indirect_call_must_be_pure_and_exchange_only_scalar_values() {
    use crate::ast::Effect;
    use crate::resource::model::EffectOp;
    use crate::types::EnumVariantInfo;

    let (mut types, packet, owner) = packet_types();
    let code = types.register_named("Code".into(), TypeKind::Enum {
        is_linear: false,
        name: "Code".into(),
        type_params: Vec::new(),
        variants: vec![EnumVariantInfo { name: "Missing".into(), payload: None }],
    });
    let int = types.i32();
    let text = types.str();
    let reference = types.reference(int, false);
    types.register_copy_impl_target(code);
    types.register_copy_impl_target(text);
    for (arg, result, effect, valid) in [
        (code, text, Effect::Pure, true),
        (int, text, Effect::Pure, true),
        (int, text, Effect::Impure, false),
        (packet, int, Effect::Pure, false),
        (reference, int, Effect::Pure, false),
        (int, owner, Effect::Pure, false),
    ] {
        let callback = types.function(Vec::new(), vec![arg], result, effect);
        let call = |arg_ty| ResourceOp::IndirectCall {
            output: Place::local("value".into(), result),
            callee: Place::local("callback".into(), callback),
            params: vec![arg],
            result,
            args: vec![Place::local("arg".into(), arg_ty)],
            effect: EffectOp::IndirectCall { effect },
            span: Span::dummy(),
        };
        assert_eq!(scalar_callback(&types, &call(arg)), valid);
        assert!(!scalar_callback(&types, &call(types.u8())));
    }
}

#[test]
fn copying_a_shared_reference_preserves_its_storage_field_only() {
    let (mut types, ty, owner) = packet_types();
    let ref_ty = types.reference(ty, false);
    let data = Place::local("input".into(), ty);
    let range = packet_range(&types, &data, owner);
    let mut cells = CellTable::default();
    cells.mark_initialized(&data);
    cells.extend_initialized_raw_byte_ranges(vec![range.clone()]);
    let mut aliases = RawCellAddressAliases::default();
    let borrow = Place::temporary(crate::resource::model::ResourceId(1), ref_ty);
    let local = Place::local("view".into(), ref_ty);
    aliases.mark(&borrow);
    mark_borrowed_storage(&types, &cells, &mut aliases, &data);
    aliases.copy_alias_if_tracked(&data, &reference_target_place(&borrow, ty));
    aliases.copy_alias_if_tracked(&borrow, &local);
    let view = packet_range(&types, &reference_target_place(&local, ty), owner);
    assert_eq!(aliases.canonicalize(&view.address), range.address);
    assert!(!aliases.contains_marked_alias(&view.count));
    assert!(!aliases.contains_marked_alias(&range.count));
}

#[test]
fn argument_projection_requires_a_moved_owner_and_its_proved_length() {
    let (types, ty, owner) = packet_types();
    let param = Place::local("input".into(), ty);
    let args = [Place::local("source".into(), ty)];
    let range = packet_range(&types, &args[0], owner);
    let function = ResourceFunction {
        name: "carry".into(),
        origin_name: "carry".into(),
        type_params: Vec::new(),
        params: vec![ResourceLocal {
            name: "input".into(), ty, mutable: false, place: param.clone(),
        }],
        result: ty,
        effect: crate::ast::Effect::Pure,
        entry_block: ResourceBlockId(0),
        blocks: Vec::new(),
        span: Span::dummy(),
    };
    let mut cells = CellTable::default();
    cells.mark_initialized(&args[0]);
    cells.extend_initialized_raw_byte_ranges(vec![range.clone()]);
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_condition(&range.count, I32ValueCondition::NonNegative);
    assert!(project_input_ranges(&types, &function, &cells, &aliases, &args, &[]).is_empty());
    cells.set_state(&args[0], CellState::Moved);
    assert!(project_input_ranges(
        &types, &function, &cells, &RawCellAddressAliases::default(), &args, &[],
    ).is_empty());
    let actual = project_input_ranges(&types, &function, &cells, &aliases, &args, &[]);
    assert_eq!(actual, vec![packet_range(&types, &param, owner)]);
    let mut unused = CellTable::default();
    unused.set_state(&args[0], CellState::Moved);
    let mut constants = RawCellAddressAliases::default();
    for value in [-1, 1, i32::MAX] {
        constants.set_i32_value(&range.count, value);
        assert!(project_input_ranges(&types, &function, &unused, &constants, &args, &[]).is_empty());
    }
    constants.set_i32_value(&range.count, 0);
    assert_eq!(project_input_ranges(&types, &function, &unused, &constants, &args, &[]), actual);
    constants.set_i32_value(&range.count, 1);
    assert!(project_input_ranges(&types, &function, &unused, &constants, &args, &[]).is_empty());
    let other = Place::local("other".into(), ty);
    cells.set_state(&other, CellState::Moved);
    assert!(project_input_ranges(&types, &function, &cells, &aliases, &[other], &[]).is_empty());
}

#[test]
fn zero_arguments_only_supplement_a_proved_field_when_stored_in_the_result() {
    use crate::resource::i32_scalar_return_facts::I32ScalarReturnAlias;
    let (types, packet, owner) = packet_types();
    let local = |name: &str, ty| ResourceLocal {
        name: name.into(), ty, mutable: false, place: Place::local(name.into(), ty),
    };
    let function = ResourceFunction {
        name: "carry".into(),
        origin_name: "carry".into(),
        type_params: Vec::new(),
        params: vec![local("data", packet), local("value", types.i32())],
        result: packet,
        effect: crate::ast::Effect::Pure,
        entry_block: ResourceBlockId(0),
        blocks: Vec::new(),
        span: Span::dummy(),
    };
    let args = [Place::local("input".into(), packet), Place::local("n".into(), types.i32())];
    let mut cells = CellTable::default();
    cells.set_state(&args[0], CellState::Moved);
    cells.mark_initialized(&args[1]);
    let actual = packet_range(&types, &args[0], owner);
    let mut aliases = RawCellAddressAliases::default();
    aliases.set_i32_value(&args[1], 0);
    aliases.add_i32_condition(&actual.count, I32ValueCondition::NonNegative);
    cells.extend_initialized_raw_byte_ranges(vec![actual.clone()]);
    let field = packet_range(&types, &function.params[0].place, owner);
    let external = InitializedRawByteRange {
        count: function.params[1].place.clone(), ..field.clone()
    };
    let project = |cells: &CellTable, returned: &[I32ScalarReturnAlias]| {
        project_input_ranges(&types, &function, cells, &aliases, &args, returned)
    };
    assert_eq!(project(&cells, &[]), vec![field.clone()]);
    let returned = I32ScalarReturnAlias {
        parameter_index: 1,
        parameter_projection: Vec::new(),
        return_projection: field.count.projections.clone(),
        scalar_ty: types.i32(),
    };
    assert_eq!(project(&cells, &[returned]), vec![field.clone(), external.clone()]);
    let second = InitializedRawByteRange { count: args[1].clone(), ..actual.clone() };
    cells.extend_initialized_raw_byte_ranges(vec![second.clone()]);
    let forward = project(&cells, &[]);
    assert_eq!(forward, vec![field, external]);
    let mut reversed = CellTable::default();
    reversed.set_state(&args[0], CellState::Moved);
    reversed.mark_initialized(&args[1]);
    reversed.extend_initialized_raw_byte_ranges(vec![second, actual]);
    assert_eq!(project(&reversed, &[]), forward);
}

#[test]
fn separate_zero_length_arguments_only_certify_their_own_parameters() {
    let (types, packet, owner) = packet_types();
    let local = |name: &str, ty| ResourceLocal {
        name: name.into(), ty, mutable: false, place: Place::local(name.into(), ty),
    };
    let function = ResourceFunction {
        name: "pack".into(),
        origin_name: "pack".into(),
        type_params: Vec::new(),
        params: vec![local("region", owner), local("used", types.i32()), local("cap", types.i32())],
        result: packet,
        effect: crate::ast::Effect::Pure,
        entry_block: ResourceBlockId(0),
        blocks: Vec::new(),
        span: Span::dummy(),
    };
    let args = [
        Place::local("data".into(), owner),
        Place::local("size".into(), types.i32()),
        Place::local("other".into(), types.i32()),
    ];
    let mut cells = CellTable::default();
    cells.set_state(&args[0], CellState::Moved);
    cells.mark_initialized(&args[1]);
    cells.mark_initialized(&args[2]);
    let expected = |index: usize| InitializedRawByteRange {
        address: region_token_raw_field_place(&types, &function.params[0].place, types.i32()),
        count: function.params[index].place.clone(),
        unit: InitializedRawRangeUnit::Bytes,
        ty: types.u8(),
    };
    for (size, cap, index) in [(0, 8, Some(1)), (2, 0, Some(2)), (-1, 8, None), (1, 8, None)] {
        let mut aliases = RawCellAddressAliases::default();
        aliases.set_i32_value(&args[1], size);
        aliases.set_i32_value(&args[2], cap);
        let ranges = project_input_ranges(&types, &function, &cells, &aliases, &args, &[]);
        assert_eq!(ranges, index.into_iter().map(expected).collect::<Vec<_>>());
    }
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_condition(&args[1], I32ValueCondition::EqZero);
    assert_eq!(project_input_ranges(&types, &function, &cells, &aliases, &args, &[]), vec![expected(1)]);
    cells.set_state(&args[1], CellState::Moved);
    assert!(project_input_ranges(&types, &function, &cells, &aliases, &args, &[]).is_empty());
}

#[test]
fn only_zero_length_can_cover_a_path_missing_the_same_storage() {
    let (types, ty, owner) = packet_types();
    let result = Place::local("output".into(), ty);
    let range = packet_range(&types, &result, owner);
    let sibling = result.clone().with_projection(
        PlaceProjection::Field { index: 2, offset_bytes: 12 }, types.i32(),
    );
    let state = || {
        let mut cells = CellTable::default();
        cells.mark_initialized(&result);
        ResourceCheckState::new(
            cells, CollectionSlotStateTable::new(), RawCellAddressAliases::default(),
            Default::default(), Default::default(), Default::default(),
        )
    };
    for (count, valid) in [(Some(0), true), (Some(1), false), (None, false)] {
        let mut paths = [state(), state()];
        paths[0].cells.extend_initialized_raw_byte_ranges(vec![range.clone()]);
        paths[1].raw_aliases.set_i32_value(&sibling, 0);
        if let Some(count) = count {
            paths[1].raw_aliases.set_i32_value(&range.count, count);
        }
        preserve_returned_ranges(&types, &result, &mut paths);
        let merged = crate::resource::initialized_path_state_merge::merge_resource_check_states(&paths);
        assert_eq!(merged.cells.initialized_raw_byte_ranges().contains(&range), valid);
    }
}

#[test]
fn a_returned_count_keeps_its_field_when_the_canonical_value_is_an_argument() {
    use crate::resource::initialized_summary_byte_range_model::RawCellInitializationReturnCount;
    use crate::resource::initialized_summary_return_byte_range_count::collect_return_count_sources;
    use crate::resource::model::ResourceId;
    use crate::resource::summary_projection::SummaryProjection;

    let (types, ty, owner) = packet_types();
    let result = Place::temporary(ResourceId(0), ty);
    let range = packet_range(&types, &result, owner);
    let input = Place::local("size".into(), types.i32());
    let mut aliases = RawCellAddressAliases::default();
    aliases.copy_scalar_facts_if_tracked(&input, &range.count);
    assert_eq!(aliases.canonicalize_scalar(&range.count), input);
    let mut cells = CellTable::default();
    cells.mark_initialized(&result);
    let sources = |cells: &CellTable| collect_return_count_sources(
        &types, &[], cells, &aliases, &range.count, core::slice::from_ref(&result),
    );
    assert_eq!(sources(&cells), vec![RawCellInitializationReturnCount::ReturnValueProjection {
        suffix: vec![SummaryProjection::Field { index: 1, offset_bytes: 8 }],
        ty: types.i32(),
    }]);
    cells.set_state(&range.count, CellState::Moved);
    assert!(sources(&cells).is_empty());
}

#[test]
fn returned_storage_keeps_its_count_only_on_the_moved_owner() {
    use crate::resource::initialized_summary_apply_return::apply_return_byte_ranges;
    use crate::resource::initialized_summary_byte_range_model::RawCellInitializationReturnCount;
    use crate::resource::model::ResourceId;
    use crate::resource::summary_projection::SummaryProjection;

    let (types, ty, owner) = packet_types();
    let result = Place::temporary(ResourceId(1), ty);
    let range = packet_range(&types, &result, owner);
    let source = Place::local("previous".into(), owner);
    let target = result.clone().with_projection(
        PlaceProjection::Field { index: 0, offset_bytes: 0 }, owner,
    );
    let raw = region_token_raw_field_place(&types, &source, types.i32());
    let length = Place::local("size".into(), types.i32());
    let field = |index, offset_bytes| SummaryProjection::Field { index, offset_bytes };
    let returned = RawCellInitializationReturnByteRange {
        address_suffix: vec![field(0, 0), field(0, 0)],
        address_ty: types.i32(),
        count: RawCellInitializationReturnCount::ReturnValueProjection {
            suffix: vec![field(1, 8)],
            ty: types.i32(),
        },
        count_nonnegative: false,
        unit: range.unit,
        ty: range.ty,
    };
    for moved in [false, true] {
        let mut cells = CellTable::default();
        cells.mark_initialized(&result);
        let mut aliases = RawCellAddressAliases::default();
        aliases.mark(&raw);
        aliases.copy_alias_if_tracked(&source, &target);
        aliases.copy_scalar_facts_if_tracked(&length, &range.count);
        if moved {
            aliases.move_owner_aliases(&source, &target);
        }
        apply_return_byte_ranges(
            &types, &mut cells, &aliases, &result, &[], &[], &[],
            core::slice::from_ref(&returned), &[],
        );
        assert_eq!(cells.initialized_raw_byte_ranges().contains(&range), moved);
        assert!(cells.initialized_raw_byte_ranges().iter().any(|stored| {
            stored.address == aliases.canonicalize(&range.address) && stored.count == length
        }));
    }

    let view = Place::local("view".into(), types.i32());
    let other = Place::local("other".into(), types.i32());
    let mut aliases = RawCellAddressAliases::default();
    aliases.mark(&view);
    aliases.copy_alias_if_tracked(&view, &range.address);
    aliases.copy_scalar_facts_if_tracked(&length, &range.count);
    assert_eq!(aliases.canonicalize(&range.address), view);
    for (address, count, element, valid) in [
        (&range.address, &length, range.ty, true),
        (&range.address, &other, range.ty, false),
        (&range.address, &length, types.i32(), false),
        (&view, &length, range.ty, false),
    ] {
        let mut cells = CellTable::default();
        cells.mark_initialized(&result);
        cells.add_initialized_raw_byte_range(address, count, range.unit, element);
        apply_return_byte_ranges(
            &types, &mut cells, &aliases, &result, &[], &[], &[],
            core::slice::from_ref(&returned), &[],
        );
        assert_eq!(cells.initialized_raw_byte_ranges().contains(&range), valid);
    }

    use crate::resource::i32_scalar_return_facts::I32ScalarReturnAlias;
    let used = Place::temporary(ResourceId(2), types.i32());
    let capacity = Place::temporary(ResourceId(3), types.i32());
    let args = [used.clone(), capacity];
    aliases.clear_scalar_facts(&range.count);
    aliases.copy_scalar_facts_if_tracked(&used, &range.count);
    assert_ne!(aliases.canonicalize_range_count(&range.count), used);
    for (parameter_index, index, offset_bytes, valid) in [
        (0, 1, 8, true), (1, 1, 8, false), (0, 2, 12, false),
    ] {
        let mut cells = CellTable::default();
        cells.mark_initialized(&result);
        cells.add_initialized_raw_byte_range(&range.address, &used, range.unit, range.ty);
        let scalar = I32ScalarReturnAlias {
            return_projection: vec![PlaceProjection::Field { index, offset_bytes }],
            parameter_index,
            parameter_projection: Vec::new(),
            scalar_ty: types.i32(),
        };
        apply_return_byte_ranges(
            &types, &mut cells, &aliases, &result, &args, &[], &[],
            core::slice::from_ref(&returned), &[scalar],
        );
        assert_eq!(cells.initialized_raw_byte_ranges().contains(&range), valid);
    }
}

#[test]
fn a_count_is_nonnegative_only_on_every_path_that_contains_its_field() {
    use crate::resource::initialized_path_state_merge::merge_resource_check_states;
    use crate::types::EnumVariantInfo;

    let (mut types, packet, owner) = packet_types();
    let result = types.register_named("Outcome".into(), TypeKind::Enum {
        is_linear: false,
        name: "Outcome".into(),
        type_params: Vec::new(),
        variants: vec![
            EnumVariantInfo { name: "Full".into(), payload: Some(packet) },
            EnumVariantInfo { name: "Empty".into(), payload: None },
        ],
    });
    let value = Place::local("value".into(), result);
    let payload = value.clone().with_projection(
        PlaceProjection::EnumPayload { variant: "Full".into() }, packet,
    );
    let range = packet_range(&types, &payload, owner);
    let state = |variant: Option<&str>, length: Option<i32>| {
        let mut cells = CellTable::default();
        cells.mark_initialized(&value);
        let mut path = ResourceCheckState::new(
            cells, CollectionSlotStateTable::new(), RawCellAddressAliases::default(),
            Default::default(), Default::default(), Default::default(),
        );
        if let Some(name) = variant {
            path.variant_initializations.record_concrete_variant(&value, name);
        }
        if variant != Some("Empty") {
            path.cells.extend_initialized_raw_byte_ranges(vec![range.clone()]);
            if let Some(length) = length {
                path.raw_aliases.set_i32_value(&range.count, length);
            }
        }
        path
    };
    let output = Place::local("output".into(), result);
    let parameter = Place::local("arg".into(), types.i32());
    let count = crate::resource::place_utils::place_with_suffix(
        &output, range.count.suffix_after(&value).unwrap(), types.i32(),
    );
    for (variant, length, expected) in [
        (Some("Empty"), None, true),
        (Some("Full"), Some(0), true),
        (Some("Full"), Some(-1), false),
        (Some("Full"), None, false),
        (None, None, false),
    ] {
        let mut paths = [state(Some("Full"), Some(1)), state(variant, length)];
        preserve_returned_ranges(&types, &value, &mut paths);
        // 内側の合流で Empty と判明した経路は、外側でも長さを持たない。
        // もう一つ Empty が合流しても、Full の符号の保証は変わらない。
        let [first, second] = paths;
        let mut paths = [first, second, state(Some("Empty"), None)];
        preserve_returned_ranges(&types, &value, &mut paths);
        let merged = merge_resource_check_states(&paths);
        let mut ranges = Vec::new();
        collect_return_initialized_raw_byte_ranges(
            &mut ranges, &types, &[], &merged.cells, &merged.raw_aliases, &value,
        );
        assert!(!ranges.is_empty());
        let proof = ProvenRanges::from_return(ranges, &types, &merged, &value);
        let mut stored = proof.ranges.clone();
        record_count_bounds(
            &types, &merged.cells, &merged.raw_aliases, &merged.variant_initializations,
            &value, &mut stored,
        );
        assert_eq!(stored.iter().any(|r| r.count_nonnegative), expected);
        let mut restored = CellTable::default();
        let mut restored_aliases = RawCellAddressAliases::default();
        apply_count_bounds(&types, &restored, &mut restored_aliases, &output, &stored);
        assert!(!restored_aliases.i32_condition_is_known_true(
            &count, I32ValueCondition::NonNegative,
        ));
        crate::resource::initialized_summary_apply_return::apply_return_byte_ranges(
            &types, &mut restored, &restored_aliases, &output, &[], &[], &[], &stored, &[],
        );
        apply_count_bounds(&types, &restored, &mut restored_aliases, &output, &stored);
        assert_eq!(
            restored_aliases.i32_condition_is_known_true(&count, I32ValueCondition::NonNegative),
            expected,
        );
        let mut aliases = RawCellAddressAliases::default();
        proof.apply_counts(&types, &mut aliases, &output);
        assert_eq!(
            aliases.i32_condition_is_known_true(&count, I32ValueCondition::NonNegative),
            expected,
        );
        let mut aliases = RawCellAddressAliases::default();
        aliases.copy_scalar_facts_if_tracked(&parameter, &count);
        apply_count_bounds(&types, &restored, &mut aliases, &output, &stored);
        proof.apply_counts(&types, &mut aliases, &output);
        assert!(!aliases.i32_condition_is_known_true(&parameter, I32ValueCondition::NonNegative));
    }
}

#[test]
fn moving_an_owner_through_a_field_retains_only_the_proven_scalar_facts() {
    use crate::resource::i32_scalar_return_facts::{
        apply_i32_scalar_return_facts, I32ScalarReturnAlias, I32ScalarReturnFacts,
    };
    use crate::resource::model::ResourceId;

    let (mut types, packet, owner) = packet_types();
    let wrapper = types.register_named("Wrapper".into(), TypeKind::Struct {
        name: "Wrapper".into(),
        type_params: Vec::new(),
        fields: vec![packet],
        field_names: vec!["packet".into()],
    });
    let source = Place::temporary(ResourceId(1), packet);
    let packed = Place::temporary(ResourceId(2), wrapper);
    let restored = Place::temporary(ResourceId(3), packet);
    let field = packed.clone().with_projection(
        PlaceProjection::Field { index: 0, offset_bytes: 0 }, packet,
    );
    let count = |value: &Place| packet_range(&types, value, owner).count;
    let other = |value: &Place| value.clone().with_projection(
        PlaceProjection::Field { index: 2, offset_bytes: 12 }, types.i32(),
    );
    for proved in [false, true] {
        let mut aliases = RawCellAddressAliases::default();
        aliases.mark(&source);
        aliases.set_i32_value(&other(&source), -1);
        if proved {
            aliases.add_i32_condition(&count(&source), I32ValueCondition::NonNegative);
        }
        for (arg, from, result, to) in [
            (&source, &source, &packed, &field),
            (&packed, &field, &restored, &restored),
        ] {
            let facts = I32ScalarReturnFacts {
                aliases: [count(from), other(from)].into_iter().zip([count(to), other(to)])
                    .map(|(input, output)| I32ScalarReturnAlias {
                        parameter_index: 0,
                        parameter_projection: input.projections,
                        return_projection: output.projections,
                        scalar_ty: types.i32(),
                    }).collect(),
                ..Default::default()
            };
            aliases.copy_alias_if_tracked(from, to);
            let mut retired = Vec::new();
            aliases.move_returned_owner_aliases(from, to, &mut retired);
            assert!(!aliases.contains_exact(from));
            assert!(apply_i32_scalar_return_facts(
                &mut aliases, result, core::slice::from_ref(arg), &facts, &types,
            ));
            for place in &retired {
                aliases.clear_scalar_facts(place);
            }
            assert_eq!(aliases.direct_i32_value(&other(from)), None);
            assert_eq!(aliases.direct_i32_value(&other(to)), Some(-1));
            assert!(!aliases.i32_condition_is_known_true(
                &count(from), I32ValueCondition::NonNegative,
            ));
            assert_eq!(aliases.i32_condition_is_known_true(
                &count(to), I32ValueCondition::NonNegative,
            ), proved);
        }
    }
}

fn packet_proof(
    types: &TypeCtx, value: &Place, range: &InitializedRawByteRange,
) -> ProvenRanges {
    let mut state = ResourceCheckState::new(
        CellTable::default(), CollectionSlotStateTable::new(), RawCellAddressAliases::default(),
        Default::default(), Default::default(), Default::default(),
    );
    state.cells.mark_initialized(value);
    state.cells.extend_initialized_raw_byte_ranges(vec![range.clone()]);
    state.raw_aliases.add_i32_condition(&range.count, I32ValueCondition::NonNegative);
    let mut ranges = Vec::new();
    collect_return_initialized_raw_byte_ranges(
        &mut ranges, types, &[], &state.cells, &state.raw_aliases, value,
    );
    assert!(!ranges.is_empty());
    ProvenRanges::from_return(ranges, types, &state, value)
}

#[test]
fn only_the_same_range_assumptions_within_one_proof_can_be_reused() {
    let (types, ty, owner) = packet_types();
    let value = Place::local("packet".into(), ty);
    let input = [packet_range(&types, &value, owner)];
    let result = packet_proof(&types, &value, &input[0]);
    let proofs = ProofStack::default();
    let outer = proofs.evaluate("outer", &input, &[], || {
        proofs.evaluate("inner", &input, &[], || result.clone());
        for _ in 0..32 {
            let proven = proofs.evaluate("inner", &input, &[], || panic!("duplicate check"));
            assert_eq!(proven.ranges, result.ranges);
            let mut aliases = RawCellAddressAliases::default();
            proven.apply_counts(&types, &mut aliases, &value);
            assert!(aliases.i32_condition_is_known_true(
                &input[0].count, I32ValueCondition::NonNegative,
            ));
        }
        assert!(proofs.evaluate("inner", &input, &[1], ProvenRanges::default).ranges.is_empty());
        let mut other = input.clone();
        other[0].count = value.clone().with_projection(
            PlaceProjection::Field { index: 2, offset_bytes: 12 }, types.i32(),
        );
        assert!(proofs.evaluate("inner", &other, &[], ProvenRanges::default).ranges.is_empty());
        let mut other = input.clone();
        other[0].ty = types.i32();
        assert!(proofs.evaluate("inner", &other, &[], ProvenRanges::default).ranges.is_empty());
        assert!(proofs.evaluate("different", &input, &[], ProvenRanges::default).ranges.is_empty());
        result.clone()
    });
    assert_eq!(outer.ranges, result.ranges);
    assert!(proofs.evaluate("inner", &input, &[], ProvenRanges::default).ranges.is_empty());
}

#[test]
fn only_descendants_of_a_reused_proof_can_hide_recursion() {
    let (types, ty, owner) = packet_types();
    let first = Place::local("first".into(), ty);
    let input = [packet_range(&types, &first, owner)];
    let other = [packet_range(&types, &Place::local("other".into(), ty), owner)];
    let result = packet_proof(&types, &first, &input[0]);
    let proofs = ProofStack::default();
    let independent = proofs.evaluate("outer", &input, &[], || {
        proofs.evaluate("A", &input, &[], || result.clone());
        proofs.evaluate("B", &input, &[], || result.clone());
        proofs.evaluate("A", &other, &[], || {
            proofs.evaluate("B", &input, &[], || panic!("independent sibling"))
        })
    });
    assert_eq!(independent.ranges, result.ranges);
    let cycle = proofs.evaluate("outer", &input, &[], || {
        proofs.evaluate("A", &input, &[], || result.clone());
        proofs.evaluate("B", &input, &[], || {
            proofs.evaluate("C", &input, &[], || {
                proofs.evaluate("A", &input, &[], || panic!("already checked"))
            })
        });
        proofs.evaluate("A", &other, &[], || {
            proofs.evaluate("B", &input, &[], || {
                proofs.evaluate("C", &input, &[], || {
                    proofs.evaluate("A", &input, &[], || panic!("recursive proof"))
                })
            })
        });
        result.clone()
    });
    assert!(cycle.ranges.is_empty());
}

#[test]
fn recursive_proofs_discard_the_entire_call_chain() {
    let (types, ty, owner) = packet_types();
    let value = Place::local("packet".into(), ty);
    let input = [packet_range(&types, &value, owner)];
    let result = packet_proof(&types, &value, &input[0]);
    let proofs = ProofStack::default();
    let answer = proofs.evaluate("outer", &input, &[], || {
        let inner = proofs.evaluate("inner", &input, &[], || {
            let cycle = proofs.evaluate("outer", &input, &[], || panic!("recursive proof"));
            assert!(cycle.ranges.is_empty());
            result.clone()
        });
        assert!(inner.ranges.is_empty());
        result.clone()
    });
    assert!(answer.ranges.is_empty());
    assert_eq!(proofs.evaluate("outer", &input, &[], || result.clone()).ranges, result.ranges);

    // 先に A から B を検査しても、後の B から A を経由する再帰を見落とさない。
    let other = [packet_range(&types, &Place::local("other".into(), ty), owner)];
    let answer = proofs.evaluate("outer", &input, &[], || {
        proofs.evaluate("A", &input, &[], || proofs.evaluate("B", &input, &[], || result.clone()));
        proofs.evaluate("B", &other, &[], || {
            proofs.evaluate("A", &input, &[], || {
                proofs.evaluate("B", &input, &[], || panic!("recursive proof"))
            })
        });
        result.clone()
    });
    assert!(answer.ranges.is_empty());

    let answer = proofs.evaluate("outer", &input, &[], || {
        for index in 0..stack::MAX_CHECKS {
            proofs.evaluate(&alloc::format!("branch{index}"), &input, &[], ProvenRanges::default);
        }
        result.clone()
    });
    assert!(answer.ranges.is_empty());
}

#[test]
fn repeated_empty_answers_consume_one_check_per_distinct_premise() {
    let (types, ty, owner) = packet_types();
    let value = Place::local("packet".into(), ty);
    let input = [packet_range(&types, &value, owner)];
    let other = [packet_range(&types, &Place::local("other".into(), ty), owner)];
    let result = packet_proof(&types, &value, &input[0]);
    let proofs = ProofStack::default();
    let answer = proofs.evaluate("outer", &input, &[], || {
        let mut checks = 0;
        for _ in 0..stack::MAX_CHECKS * 2 {
            let empty = proofs.evaluate("branch", &input, &[1], || {
                checks += 1;
                proofs.reject_loop();
                result.clone()
            });
            assert!(empty.ranges.is_empty());
        }
        assert_eq!(checks, 1);
        for (ranges, addresses) in [(&other, [1]), (&input, [2])] {
            let checked = proofs.evaluate("branch", ranges, &addresses, || result.clone());
            assert_eq!(checked.ranges, result.ranges);
        }
        result.clone()
    });
    assert_eq!(answer.ranges, result.ranges);
    let fresh = proofs.evaluate("branch", &input, &[1], || result.clone());
    assert_eq!(fresh.ranges, result.ranges);
}

#[test]
fn a_cached_empty_answer_does_not_hide_a_transitive_cycle() {
    let (types, ty, owner) = packet_types();
    let value = Place::local("packet".into(), ty);
    let input = [packet_range(&types, &value, owner)];
    let result = packet_proof(&types, &value, &input[0]);
    let proofs = ProofStack::default();
    let answer = proofs.evaluate("outer", &input, &[], || {
        // 関係のない枝を先に完了し、依存先をビット列の上位側に置く。
        for index in 0..stack::MAX_CHECKS / 2 {
            proofs.evaluate(&alloc::format!("sibling{index}"), &input, &[], ProvenRanges::default);
        }
        proofs.evaluate("A", &input, &[], || {
            proofs.evaluate("B", &input, &[], ProvenRanges::default)
        });
        proofs.evaluate("C", &input, &[], || {
            proofs.evaluate("A", &input, &[], || panic!("already checked"))
        });
        proofs.evaluate("B", &input, &[1], || {
            proofs.evaluate("C", &input, &[], || {
                proofs.evaluate("A", &input, &[], || {
                    proofs.evaluate("B", &input, &[], || panic!("recursive proof"))
                })
            })
        });
        result.clone()
    });
    assert!(answer.ranges.is_empty());
}

#[test]
fn proof_depth_is_independent_of_the_number_of_completed_branches() {
    fn descend(
        proofs: &ProofStack,
        input: &[InitializedRawByteRange],
        result: &ProvenRanges,
        depth: usize,
    ) -> ProvenRanges {
        if depth == 0 {
            return result.clone();
        }
        proofs.evaluate(&alloc::format!("f{depth}"), input, &[], || {
            descend(proofs, input, result, depth - 1)
        })
    }
    let (types, ty, owner) = packet_types();
    let value = Place::local("packet".into(), ty);
    let input = [packet_range(&types, &value, owner)];
    let result = packet_proof(&types, &value, &input[0]);
    let proofs = ProofStack::default();
    assert_eq!(descend(&proofs, &input, &result, stack::MAX_DEPTH).ranges, result.ranges);
    assert!(descend(&proofs, &input, &result, stack::MAX_DEPTH + 1).ranges.is_empty());
    let answer = proofs.evaluate("outer", &input, &[], || {
        for index in 0..stack::MAX_CHECKS - 1 {
            proofs.evaluate(&alloc::format!("branch{index}"), &input, &[], || result.clone());
        }
        result.clone()
    });
    assert_eq!(answer.ranges, result.ranges);
}

#[test]
fn loop_guarantees_require_all_nested_checks_in_the_same_function() {
    let proofs = ProofStack::default();
    assert!(proofs.check_loop(|| {
        proofs.reject_nested_loop();
        Some(())
    }).is_none());
    assert!(proofs.check_loop(|| {
        proofs.evaluate("other", &[], &[], || {
            proofs.reject_nested_loop();
            proofs.reject_loop();
            ProvenRanges::default()
        });
        Some(())
    }).is_some());
    assert!(proofs.check_loop(|| {
        let _ = proofs.check_loop(|| None::<()>);
        Some(())
    }).is_none());
    assert_eq!(proofs.check_loop(|| Some(17)), Some(17));
}

#[test]
fn loop_checks_bound_replay_and_reset_for_the_next_independent_loop() {
    fn descend(proofs: &ProofStack, depth: usize) -> Option<()> {
        if depth == 0 { return Some(()); }
        proofs.check_loop(|| descend(proofs, depth - 1))
    }
    let proofs = ProofStack::default();
    assert!(descend(&proofs, stack::MAX_DEPTH).is_some());
    assert!(descend(&proofs, stack::MAX_DEPTH + 1).is_none());
    assert!(proofs.check_loop(|| {
        for _ in 0..stack::MAX_CHECKS {
            let _ = proofs.check_loop(|| Some(()));
        }
        Some(())
    }).is_none());
    assert!(descend(&proofs, stack::MAX_DEPTH).is_some());
}

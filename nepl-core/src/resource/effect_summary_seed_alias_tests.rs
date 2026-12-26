use alloc::{string::ToString, vec};

use super::*;
use crate::resource::effect_summary::{RawPointerReturnSummary, RawPointerReturnSummaryIndex};
use crate::resource::model::{ResourceId, ResourceOffset};
use crate::types::EnumVariantInfo;

fn payload(name: &str) -> PlaceProjection {
    PlaceProjection::EnumPayload {
        variant: name.to_string(),
    }
}

fn first() -> PlaceProjection {
    PlaceProjection::TupleField {
        index: 0,
        offset_bytes: 0,
    }
}

fn option_of(types: &mut TypeCtx, item: TypeId) -> TypeId {
    let parameter = types.fresh_var(None);
    let base = types.register_named(
        "Option".to_string(),
        TypeKind::Enum {
            name: "Option".to_string(),
            is_linear: false,
            type_params: vec![parameter],
            variants: vec![
                EnumVariantInfo {
                    name: "Some".to_string(),
                    payload: Some(parameter),
                },
                EnumVariantInfo {
                    name: "None".to_string(),
                    payload: None,
                },
            ],
        },
    );
    types.apply(base, vec![item])
}

#[test]
fn a_returned_payload_cannot_add_a_variant_to_a_scalar_source() {
    let mut types = TypeCtx::new();
    let scalar = types.i32();
    let option = option_of(&mut types, scalar);
    let input = Place::temporary(ResourceId(1), option);
    let output = Place::temporary(ResourceId(2), option);
    let source = input.clone().with_projection(payload("Some"), scalar);
    let child = output.clone().with_projection(payload("Some"), scalar);
    let mapping = |projections, ty| ParameterReturn {
        parameter_index: 0,
        source_projections: vec![payload("Some")],
        source_ty: scalar,
        return_projections: projections,
        return_ty: ty,
    };
    // 合流後の要約には、戻り値全体とその一部が同じ引数を由来とする場合がある。
    let summaries = [RawPointerReturnSummary {
        function: "join".to_string(),
        parameter_returns: vec![
            mapping(vec![], option),
            mapping(vec![payload("Some")], scalar),
        ],
    }];
    let index = RawPointerReturnSummaryIndex::new(&summaries);
    let mut aliases = ParameterSeedAliases::new(
        &input,
        Some(&types),
        ParameterReturnSummaries::Pointer(&index),
    );
    let mut places = Vec::new();
    aliases.record_call("join", core::slice::from_ref(&input), &output, &mut places);
    aliases.collect_sources(&output, &mut places);
    aliases.collect_sources(&child, &mut places);
    assert_eq!(places, vec![source]);
}

#[test]
fn copying_a_parent_preserves_only_children_the_target_can_hold() {
    let mut types = TypeCtx::new();
    let scalar = types.i32();
    let pair = types.tuple(vec![scalar, scalar]);
    let parameter = Place::temporary(ResourceId(1), scalar);
    let parent = Place::temporary(ResourceId(2), pair);
    let scalar_target = Place::temporary(ResourceId(3), scalar);
    let pair_target = Place::temporary(ResourceId(4), pair);
    let index = RawPointerReturnSummaryIndex::new(&[]);
    let mut aliases = ParameterSeedAliases::new(
        &parameter,
        Some(&types),
        ParameterReturnSummaries::Pointer(&index),
    );
    aliases.record_copy(&parameter, &parent.clone().with_projection(first(), scalar));
    aliases.record_copy(&parent, &scalar_target);
    aliases.record_copy(&parent, &pair_target);
    let mut places = Vec::new();
    aliases.collect_sources(&scalar_target.with_projection(first(), scalar), &mut places);
    assert!(places.is_empty());
    aliases.collect_sources(&pair_target.with_projection(first(), scalar), &mut places);
    assert_eq!(places, vec![parameter]);
}

#[test]
fn a_borrowed_generic_payload_keeps_its_concrete_field_type() {
    let mut types = TypeCtx::new();
    let scalar = types.i32();
    let pair = types.tuple(vec![scalar, scalar]);
    let option = option_of(&mut types, pair);
    let reference = types.reference(option, false);
    let input = Place::temporary(ResourceId(1), option);
    let borrow = Place::temporary(ResourceId(2), reference);
    let index = RawPointerReturnSummaryIndex::new(&[]);
    let mut aliases = ParameterSeedAliases::new(
        &input,
        Some(&types),
        ParameterReturnSummaries::Pointer(&index),
    );
    aliases.record_borrow(&input, &borrow);
    let field = borrow
        .with_projection(PlaceProjection::Deref, option)
        .with_projection(payload("Some"), pair)
        .with_projection(first(), scalar);
    let mut places = Vec::new();
    aliases.collect_sources(&field, &mut places);
    let expected = input
        .clone()
        .with_projection(payload("Some"), pair)
        .with_projection(first(), scalar);
    assert_eq!(places, vec![expected]);
    places.clear();
    aliases.collect_sources(
        &input.clone().with_projection(payload("None"), scalar),
        &mut places,
    );
    assert!(places.is_empty());
}

#[test]
fn unresolved_types_and_untyped_summaries_keep_possible_sources() {
    let mut types = TypeCtx::new();
    let var = types.fresh_var(None);
    let scalar = types.i32();
    let index = RawPointerReturnSummaryIndex::new(&[]);
    for (ty, context) in [(var, Some(&types)), (scalar, None)] {
        let parameter = Place::temporary(ResourceId(1), ty);
        let alias = Place::temporary(ResourceId(2), ty);
        let mut aliases = ParameterSeedAliases::new(
            &parameter,
            context,
            ParameterReturnSummaries::Pointer(&index),
        );
        aliases.record_copy(&parameter, &alias);
        let mut places = Vec::new();
        aliases.collect_sources(&alias.with_projection(first(), scalar), &mut places);
        assert_eq!(places, vec![parameter.with_projection(first(), scalar)]);
    }
}

#[test]
fn a_raw_memory_view_cannot_be_discarded_as_a_scalar_field() {
    let types = TypeCtx::new();
    let address = Place::temporary(ResourceId(1), types.i32());
    let index = RawPointerReturnSummaryIndex::new(&[]);
    let aliases = ParameterSeedAliases::new(
        &address,
        Some(&types),
        ParameterReturnSummaries::Pointer(&index),
    );
    let raw = address
        .clone()
        .with_projection(PlaceProjection::Deref, types.i32());
    let offset = address
        .clone()
        .with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Known(8)),
            types.i32(),
        )
        .with_projection(PlaceProjection::Deref, types.i32());
    let mut places = Vec::new();
    aliases.collect_sources(&raw, &mut places);
    aliases.collect_sources(&offset, &mut places);
    assert_eq!(places, vec![raw, offset]);
}

#[test]
fn a_named_alias_of_an_enum_keeps_its_existing_payload() {
    let mut types = TypeCtx::new();
    let scalar = types.i32();
    let alias = types.register_named("Alias".to_string(), TypeKind::Named("Choice".to_string()));
    types.register_named(
        "Choice".to_string(),
        TypeKind::Enum {
            name: "Choice".to_string(),
            is_linear: false,
            type_params: vec![],
            variants: vec![EnumVariantInfo {
                name: "Value".to_string(),
                payload: Some(scalar),
            }],
        },
    );
    let input = Place::temporary(ResourceId(1), alias);
    let index = RawPointerReturnSummaryIndex::new(&[]);
    let aliases = ParameterSeedAliases::new(
        &input,
        Some(&types),
        ParameterReturnSummaries::Pointer(&index),
    );
    let mut places = Vec::new();
    let value = input.clone().with_projection(payload("Value"), scalar);
    aliases.collect_sources(&value, &mut places);
    aliases.collect_sources(
        &input.clone().with_projection(payload("Absent"), scalar),
        &mut places,
    );
    assert_eq!(places, vec![value]);
}

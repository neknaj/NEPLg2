use super::*;
use alloc::vec;
use crate::resource::model::Place;
use crate::source_map::CompilerMemoryType;
use crate::types::TypeKind;

fn fixture() -> (TypeCtx, Vec<ResourceLocal>) {
    let mut types = TypeCtx::new();
    let int = types.i32();
    let byte = types.u8();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(int);
    types.register_copy_impl_target(byte);
    let parameter = types.fresh_var(Some("T".into()));
    let token = types.register_named("Storage".into(), TypeKind::Struct {
        name: "Storage".into(),
        type_params: vec![parameter],
        fields: vec![int, int],
        field_names: vec!["raw".into(), "size".into()],
    });
    types.mark_compiler_memory_type(token, CompilerMemoryType::OwnerToken);
    let owner = types.apply(token, vec![byte]);
    let ty = types.tuple(vec![owner, int, int]);
    let params = ["left", "right"].iter().map(|&name| ResourceLocal {
        name: name.into(),
        ty,
        mutable: false,
        place: Place::local(name.into(), ty),
    }).collect();
    (types, params)
}

fn read(types: &TypeCtx, index: usize) -> RawCellInitializationVariantParamRequirement {
    RawCellInitializationVariantParamRequirement {
        variant: None,
        guards: vec![ReadGuard::Value(Operand::Literal(0), I32ValueCondition::NonNegative)],
        byte_count: Some(ReadByteCount::OwnedPrefix(CountTerm::Projected {
            parameter: index,
            path: vec![Selector::Tuple(1)].into_boxed_slice(),
        })),
        param_index: index,
        suffix: vec![
            SummaryProjection::TupleField { index: 0, offset_bytes: 0 },
            SummaryProjection::Field { index: 0, offset_bytes: 0 },
            SummaryProjection::StorageOffset(SummaryOffset::Known(0)),
            SummaryProjection::Deref,
        ],
        ty: types.u8(),
    }
}

#[test]
fn each_prefix_requires_its_own_owner_and_nonnegative_length() {
    let (types, params) = fixture();
    let args = params.iter().map(|p| p.place.clone()).collect::<Vec<_>>();
    let left = read(&types, 0);
    let right = read(&types, 1);
    let a = left.owned_prefix(&types, &params).unwrap();
    let b = right.owned_prefix(&types, &params).unwrap();
    let mut aliases = RawCellAddressAliases::default();
    let mut cells = CellTable::default();
    cells.extend_initialized_raw_byte_ranges(vec![a.clone(), b.clone()]);
    let covers = |read: &RawCellInitializationVariantParamRequirement, address: &Place, aliases: &RawCellAddressAliases| {
        read.byte_count.as_ref().unwrap().covered(
            &types, &cells, aliases, None, &args, address, types.u8(),
        )
    };
    assert!(!covers(&left, &a.address, &aliases));
    aliases.add_i32_condition(&a.count, I32ValueCondition::NonNegative);
    assert!(covers(&left, &a.address, &aliases));
    assert!(!covers(&right, &b.address, &aliases));
    aliases.add_i32_condition(&b.count, I32ValueCondition::NonNegative);
    assert!(covers(&right, &b.address, &aliases));
    assert!(!covers(&right, &a.address, &aliases));
    let mut negative = RawCellAddressAliases::default();
    negative.set_i32_value(&a.count, -1);
    assert!(!covers(&left, &a.address, &negative));
}

#[test]
fn an_owned_read_pairs_the_length_with_the_same_payload() {
    use crate::resource::model::PlaceProjection;
    use crate::types::EnumVariantInfo;

    let (mut types, mut params) = fixture();
    let packet = params[0].ty;
    let result = types.register_named("Envelope".into(), TypeKind::Enum {
        is_linear: false,
        name: "Envelope".into(),
        type_params: Vec::new(),
        variants: vec![
            EnumVariantInfo { name: "Full".into(), payload: Some(packet) },
            EnumVariantInfo { name: "Other".into(), payload: Some(packet) },
        ],
    });
    params[0].ty = result;
    params[0].place.ty = result;
    let length = params[0].place.clone().with_projection(
        PlaceProjection::EnumPayload { variant: "Full".into() }, packet,
    ).with_projection(
        PlaceProjection::TupleField { index: 1, offset_bytes: 8 }, types.i32(),
    );
    let count = CountTerm::payload_length(&types, &params[0], 0, &length).unwrap();
    let mut value = read(&types, 0);
    value.suffix.insert(0, SummaryProjection::EnumPayload { variant: "Full".into() });
    value.byte_count = Some(ReadByteCount::OwnedPrefix(count.clone()));
    assert_eq!(value.owned_prefix(&types, &params).unwrap().count, length);
    let args = [params[0].place.clone()];
    let mut variants = PendingVariantRawCellInitializations::default();
    assert!(!value.inactive_owned_prefix(&types, &args, &variants));
    variants.record_concrete_variant(&args[0], "Full");
    assert!(!value.inactive_owned_prefix(&types, &args, &variants));
    variants.record_returned_range_variant(&args[0], "Other");
    assert!(!value.inactive_owned_prefix(&types, &args, &variants));
    variants.record_concrete_variant(&args[0], "Other");
    assert!(value.inactive_owned_prefix(&types, &args, &variants));
    assert!(!ReadByteCount::Value(count.clone()).valid(&types, &params, types.u8()));
    assert!(!ReadByteCount::Difference(count.clone(), count).valid(&types, &params, types.u8()));
    value.suffix[0] = SummaryProjection::EnumPayload { variant: "Other".into() };
    assert!(value.owned_prefix(&types, &params).is_none());
    assert!(!value.inactive_owned_prefix(&types, &args, &variants));
    params[0].mutable = true;
    assert!(CountTerm::payload_length(&types, &params[0], 0, &length).is_none());
}

#[test]
fn a_conditional_read_or_different_projection_is_not_an_entry_assumption() {
    let (types, mut params) = fixture();
    let base = read(&types, 0);
    let mut different = base.clone();
    different.param_index = 1;
    assert!(different.owned_prefix(&types, &params).is_none());
    let mut conditional = base.clone();
    conditional.variant = Some("Ok".into());
    assert!(conditional.owned_prefix(&types, &params).is_none());
    conditional.variant = None;
    conditional.guards[0] = ReadGuard::Value(Operand::Literal(-1), I32ValueCondition::NonNegative);
    assert!(conditional.owned_prefix(&types, &params).is_none());
    let mut offset = base.clone();
    offset.suffix[2] = SummaryProjection::StorageOffset(SummaryOffset::Known(1));
    assert!(offset.owned_prefix(&types, &params).is_none());
    offset.suffix[2] = SummaryProjection::StorageOffset(SummaryOffset::Known(0));
    offset.suffix[1] = SummaryProjection::Field { index: 1, offset_bytes: 4 };
    assert!(offset.owned_prefix(&types, &params).is_none());
    params[0].mutable = true;
    assert!(base.owned_prefix(&types, &params).is_none());
}

#[test]
fn a_reused_element_count_requires_the_same_layout_and_an_immutable_count() {
    let (types, mut params) = fixture();
    let count = CountTerm::Direct(Operand::Parameter(0));
    let term = ReadByteCount::Elements { count, stride: 4 };
    assert!(!term.valid(&types, &params, types.i32()));
    params[0].ty = types.i32();
    params[0].place.ty = types.i32();
    assert!(term.valid(&types, &params, types.i32()));
    assert!(!term.valid(&types, &params, types.u8()));
    params[0].mutable = true;
    assert!(!term.valid(&types, &params, types.i32()));
}

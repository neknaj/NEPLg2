use super::*;
use alloc::boxed::Box;
use alloc::string::ToString;

fn parameter(name: &str, types: &TypeCtx) -> ResourceLocal {
    ResourceLocal {
        name: name.to_string(),
        ty: types.i32(),
        mutable: false,
        place: Place::local(name.to_string(), types.i32()),
    }
}

fn address(base: &Place, offset: ResourceOffset) -> Place {
    base.clone()
        .with_projection(PlaceProjection::StorageOffset(offset), base.ty)
}

#[test]
fn memory_requirement_substitutes_the_address_and_each_offset_operand() {
    let types = TypeCtx::new();
    let aliases = RawCellAddressAliases::default();
    let params = [
        parameter("data", &types),
        parameter("value", &types),
        parameter("index", &types),
    ];
    let base = parameter("buffer", &types).place;
    let args = [
        base.clone(),
        Place::i32_constant(123, types.i32()),
        Place::i32_constant(3, types.i32()),
    ];
    let index = Box::new(params[2].place.clone());
    for (offset, expected) in [
        (
            ResourceOffset::Symbolic {
                place: index.clone(),
            },
            3,
        ),
        (
            ResourceOffset::ScaledSymbolic {
                place: index.clone(),
                scale: 4,
            },
            12,
        ),
        (
            ResourceOffset::Offset {
                place: index.clone(),
                offset: -1,
            },
            2,
        ),
        (
            ResourceOffset::ScaledOffset {
                place: index,
                scale: 4,
                offset: 2,
            },
            20,
        ),
    ] {
        let source = address(&params[0].place, offset);
        let summary = summarize_memory_arg(
            &types,
            &aliases,
            &params,
            &source,
            HostMemoryArgRole::Address,
        )
        .unwrap();
        assert_eq!(
            instantiate_memory_requirement_arg(&types, &aliases, &args, &summary),
            address(&base, ResourceOffset::Known(expected)),
        );
    }
}

#[test]
fn memory_requirement_cannot_transfer_a_callee_temporary_to_the_caller() {
    let types = TypeCtx::new();
    let aliases = RawCellAddressAliases::default();
    let params = [parameter("data", &types), parameter("value", &types)];
    let position = Place::temporary(super::super::model::ResourceId(7), types.i32());
    let source = address(
        &params[0].place,
        ResourceOffset::Symbolic {
            place: Box::new(position),
        },
    );
    assert!(summarize_memory_arg(
        &types,
        &aliases,
        &params,
        &source,
        HostMemoryArgRole::Address
    )
    .is_none());
}

#[test]
fn memory_requirement_preserves_a_negative_shift_until_the_caller_can_resolve_it() {
    let types = TypeCtx::new();
    let aliases = RawCellAddressAliases::default();
    let params = [parameter("data", &types), parameter("index", &types)];
    let base = parameter("buffer", &types).place;
    let index = Place::i32_constant(0, types.i32());
    let args = [base.clone(), index.clone()];
    let shifted = |place| ResourceOffset::Offset {
        place: Box::new(place),
        offset: -1,
    };
    let source = address(&params[0].place, shifted(params[1].place.clone()));
    let summary = summarize_memory_arg(
        &types,
        &aliases,
        &params,
        &source,
        HostMemoryArgRole::Address,
    )
    .unwrap();
    assert_eq!(
        instantiate_memory_requirement_arg(&types, &aliases, &args, &summary),
        address(&base, shifted(index)),
    );
}

use alloc::string::ToString;
use alloc::vec;

use crate::source_map::CompilerMemoryType;
use crate::types::{EnumVariantInfo, TypeCtx, TypeId, TypeKind};

use super::collection_slot_owner_carrier::type_carries_collection_slot_owner;
use super::collection_slot_storage_carrier::type_can_carry_collection_slot_storage;

fn register_region_token(types: &mut TypeCtx) -> TypeId {
    let i32_ty = types.i32();
    let region_token_ty = types.register_named(
        "RegionToken".to_string(),
        TypeKind::Struct {
            name: "RegionToken".to_string(),
            type_params: vec![],
            fields: vec![i32_ty, i32_ty],
            field_names: vec!["raw".to_string(), "size".to_string()],
        },
    );
    types.mark_compiler_memory_type(region_token_ty, CompilerMemoryType::OwnerToken);
    region_token_ty
}

fn register_mem_ptr(types: &mut TypeCtx) -> TypeId {
    let i32_ty = types.i32();
    let mem_ptr_ty = types.register_named(
        "MemPtr".to_string(),
        TypeKind::Struct {
            name: "MemPtr".to_string(),
            type_params: vec![],
            fields: vec![i32_ty],
            field_names: vec!["raw".to_string()],
        },
    );
    types.mark_compiler_memory_type(mem_ptr_ty, CompilerMemoryType::RawPointer);
    mem_ptr_ty
}

fn register_generic_region_token(types: &mut TypeCtx) -> TypeId {
    let i32_ty = types.i32();
    let value_ty = types.fresh_var(Some("T".to_string()));
    let region_token_ty = types.register_named(
        "GenericRegionToken".to_string(),
        TypeKind::Struct {
            name: "GenericRegionToken".to_string(),
            type_params: vec![value_ty],
            fields: vec![i32_ty, i32_ty],
            field_names: vec!["raw".to_string(), "size".to_string()],
        },
    );
    types.mark_compiler_memory_type(region_token_ty, CompilerMemoryType::OwnerToken);
    region_token_ty
}

fn register_generic_vec(types: &mut TypeCtx) -> TypeId {
    let i32_ty = types.i32();
    let value_ty = types.fresh_var(Some("T".to_string()));
    let region_token_ty = register_generic_region_token(types);
    let region_payload_ty = types.apply(region_token_ty, vec![value_ty]);
    let storage_ty = types.register_named(
        "GenericVecStorage".to_string(),
        TypeKind::Enum {
            is_linear: false,
            name: "GenericVecStorage".to_string(),
            type_params: vec![value_ty],
            variants: vec![
                EnumVariantInfo {
                    name: "Empty".to_string(),
                    payload: None,
                },
                EnumVariantInfo {
                    name: "Owned".to_string(),
                    payload: Some(region_payload_ty),
                },
            ],
        },
    );
    let storage_payload_ty = types.apply(storage_ty, vec![value_ty]);
    types.register_named(
        "GenericVec".to_string(),
        TypeKind::Struct {
            name: "GenericVec".to_string(),
            type_params: vec![value_ty],
            fields: vec![i32_ty, i32_ty, storage_payload_ty],
            field_names: vec!["len".to_string(), "cap".to_string(), "storage".to_string()],
        },
    )
}

#[test]
fn mem_ptr_is_non_owning_for_collection_slot_transfer() {
    let mut types = TypeCtx::new();
    let mem_ptr_ty = register_mem_ptr(&mut types);

    assert!(!type_carries_collection_slot_owner(&types, mem_ptr_ty));
}

#[test]
fn reference_to_region_token_is_non_owning_for_collection_slot_transfer() {
    let mut types = TypeCtx::new();
    let region_token_ty = register_region_token(&mut types);
    let shared_region_ref_ty = types.reference(region_token_ty, false);
    let mutable_region_ref_ty = types.reference(region_token_ty, true);

    assert!(!type_carries_collection_slot_owner(
        &types,
        shared_region_ref_ty
    ));
    assert!(!type_carries_collection_slot_owner(
        &types,
        mutable_region_ref_ty
    ));
}

#[test]
fn structural_storage_carrier_owns_collection_slots() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let region_token_ty = register_region_token(&mut types);
    let storage_ty = types.register_named(
        "VecStorage".to_string(),
        TypeKind::Enum {
            is_linear: false,
            name: "VecStorage".to_string(),
            type_params: vec![],
            variants: vec![
                EnumVariantInfo {
                    name: "Empty".to_string(),
                    payload: None,
                },
                EnumVariantInfo {
                    name: "Owned".to_string(),
                    payload: Some(region_token_ty),
                },
            ],
        },
    );
    let vec_ty = types.register_named(
        "Vec".to_string(),
        TypeKind::Struct {
            name: "Vec".to_string(),
            type_params: vec![],
            fields: vec![i32_ty, i32_ty, storage_ty],
            field_names: vec!["len".to_string(), "cap".to_string(), "storage".to_string()],
        },
    );

    assert!(type_carries_collection_slot_owner(&types, region_token_ty));
    assert!(type_carries_collection_slot_owner(&types, storage_ty));
    assert!(type_carries_collection_slot_owner(&types, vec_ty));
}

#[test]
fn generic_storage_carrier_uses_applied_copy_payload_type() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    let vec_ty = register_generic_vec(&mut types);
    let vec_i32_ty = types.apply(vec_ty, vec![types.i32()]);

    assert!(!type_carries_collection_slot_owner(&types, vec_i32_ty));
    assert!(!type_can_carry_collection_slot_storage(&types, vec_i32_ty));
}

#[test]
fn generic_storage_carrier_keeps_applied_non_copy_payload_type() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    let payload_ty = types.register_named(
        "OwnedPayload".to_string(),
        TypeKind::Struct {
            name: "OwnedPayload".to_string(),
            type_params: vec![],
            fields: vec![],
            field_names: vec![],
        },
    );
    let vec_ty = register_generic_vec(&mut types);
    let vec_payload_ty = types.apply(vec_ty, vec![payload_ty]);

    assert!(type_carries_collection_slot_owner(&types, vec_payload_ty));
    assert!(type_can_carry_collection_slot_storage(
        &types,
        vec_payload_ty
    ));
}

#[test]
fn storage_query_preserves_the_type_argument_through_distinct_generic_parameters() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.i32());
    let vec_ty = register_generic_vec(&mut types);
    let element = types.fresh_var(Some("Element".to_string()));
    let inner = types.apply(vec_ty, vec![element]);
    let wrapper = types.register_named(
        "Row".to_string(),
        TypeKind::Struct {
            name: "Row".to_string(),
            type_params: vec![element],
            fields: vec![inner],
            field_names: vec!["values".to_string()],
        },
    );
    let row = types.apply(wrapper, vec![types.i32()]);
    assert!(!type_can_carry_collection_slot_storage(&types, row));
    let owned = types.apply(wrapper, vec![row]);
    assert!(type_can_carry_collection_slot_storage(&types, owned));
}

#[test]
fn an_unbound_parameter_may_carry_storage_but_is_not_an_established_owner() {
    let mut types = TypeCtx::new();
    let element = types.fresh_var(Some("Element".to_string()));
    assert!(type_can_carry_collection_slot_storage(&types, element));
    assert!(!type_carries_collection_slot_owner(&types, element));
}

use alloc::vec;

use super::super::model::PlaceProjection;
use super::super::owner_summary_i32_leaf::raw_i32_owner_leaf_places;
use super::*;
use crate::resource_primitives::CompilerMemoryFieldSpec;
use crate::source_map::CompilerMemoryType;
use crate::span::Span;
use crate::types::{EnumVariantInfo, TypeId, TypeKind};

/// 借用元と参照先を個別に展開し、同じ経路の先頭の葉を選ぶ場合と比較する。
fn check_shared_borrow(types: &mut TypeCtx, ty: TypeId, expected_leaves: usize) {
    let container = types.tuple(vec![ty]);
    let source = Place::local("source".into(), container).with_projection(
        PlaceProjection::TupleField {
            index: 0,
            offset_bytes: 0,
        },
        ty,
    );
    let output = Place::local("reference".into(), types.reference(ty, false));
    let target = reference_target_place(&output, source.ty);
    let mut aliases = RawCellAddressAliases::default();
    let mut views = RawAddressViewTable::default();
    let mut origins = StorageOriginTable::default();
    aliases.mark(&target);
    views.mark(&target);
    views.mark_non_owning(&source);
    origins.mark_owned(&target);
    let leaves = if type_can_seed_raw_address_alias(types, source.ty)
        || type_can_seed_raw_address_alias(types, target.ty)
    {
        raw_i32_owner_leaf_places(types, &source)
    } else {
        vec![]
    };
    assert_eq!(leaves.len(), expected_leaves);
    for leaf in &leaves {
        aliases.mark(&leaf.place);
        origins.mark_owned(&leaf.place);
    }
    let mut expected_aliases = aliases.clone();
    let mut expected_views = views.clone();
    let mut expected_origins = origins.clone();
    expected_aliases.clear(&target);
    expected_origins.clear(&target);
    if leaves.is_empty() {
        expected_views.copy_non_owning(&source, &target);
    } else {
        let targets = raw_i32_owner_leaf_places(types, &target);
        assert_eq!(targets.len(), leaves.len());
        expected_views.clear(&target);
        for (leaf, corresponding) in leaves.iter().zip(&targets) {
            assert_eq!(leaf.suffix, corresponding.suffix);
            assert_eq!(leaf.place.ty, corresponding.place.ty);
            let first = targets
                .iter()
                .find(|item| item.suffix == leaf.suffix)
                .unwrap();
            expected_aliases.copy_explicit_raw_address_alias(&leaf.place, &first.place);
            expected_origins.copy_origin(&leaf.place, &first.place);
            expected_views.mark_non_owning_projection(&first.place);
        }
    }

    let summaries = OwnerReturnSummaryIndex::new(&[]);
    let mut engine = ResourceOwnerCheckEngine {
        function: "shared",
        types,
        summaries: &summaries,
        diagnostics: vec![],
        deferred: Default::default(),
        owner_extent_requirements: vec![],
        memory_span_requirements: vec![],
        params: &[],
        owner_leaf_projection_cache: Default::default(),
    };
    engine.check_op(
        &mut OwnerTable::default(),
        &mut FunctionAliasTable::default(),
        &mut aliases,
        &mut views,
        &mut origins,
        &mut PendingRawReallocs::default(),
        &mut PendingVariantOwnerEffects::default(),
        &ResourceOp::Borrow {
            source,
            output,
            kind: BorrowKind::Shared,
            synthetic: false,
            span: Span::dummy(),
        },
    );
    assert!(engine.diagnostics.is_empty());
    assert_eq!(aliases, expected_aliases);
    assert_eq!(views.oracle_snapshot(), expected_views.oracle_snapshot());
    assert_eq!(origins.oracle_snapshot(), expected_origins.oracle_snapshot());
}

fn carrier(
    types: &mut TypeCtx,
    name: &str,
    kind: CompilerMemoryType,
    field: &str,
    ty: TypeId,
) -> TypeId {
    let param = types.fresh_var(Some("T".into()));
    let mut fields = vec![param];
    let mut field_names = vec![field.into()];
    if kind == CompilerMemoryType::OwnerToken {
        fields.push(types.i32());
        field_names.push(CompilerMemoryFieldSpec::SizeI32.name().into());
    }
    let base = types.register_named(
        name.into(),
        TypeKind::Struct {
            name: name.into(),
            type_params: vec![param],
            fields,
            field_names,
        },
    );
    types.mark_compiler_memory_type(base, kind);
    types.apply(base, vec![ty])
}

#[test]
fn shared_borrow_keeps_only_owner_token_addresses_and_handles_missing_fields() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let raw = CompilerMemoryFieldSpec::RawI32.name();
    let token = carrier(&mut types, "Token", CompilerMemoryType::OwnerToken, raw, i32_ty);
    let absent = carrier(
        &mut types,
        "Absent",
        CompilerMemoryType::OwnerToken,
        "other",
        i32_ty,
    );
    let boxed = types.box_ty(token);
    let nested = types.tuple(vec![token, token]);
    let mixed = types.tuple(vec![i32_ty, token, nested, absent]);
    check_shared_borrow(&mut types, i32_ty, 0);
    check_shared_borrow(&mut types, absent, 0);
    check_shared_borrow(&mut types, boxed, 0);
    check_shared_borrow(&mut types, mixed, 3);
}

#[test]
fn shared_borrow_retains_repeated_paths_and_cuts_recursive_payloads() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let word = types.register_named("Word".into(), TypeKind::I32);
    let raw = CompilerMemoryFieldSpec::RawI32.name();
    let first = carrier(&mut types, "First", CompilerMemoryType::RawPointer, raw, i32_ty);
    let next = carrier(&mut types, "Next", CompilerMemoryType::RawPointer, raw, word);
    let root = types.register_named("Choice".into(), TypeKind::Named("Choice".into()));
    let variant = |name: &str, payload| EnumVariantInfo {
        name: name.into(),
        payload,
    };
    types.register_named(
        "Choice".into(),
        TypeKind::Enum {
            is_linear: false,
            name: "Choice".into(),
            type_params: vec![],
            variants: vec![
                variant("Empty", None),
                variant("Recursive", Some(root)),
                variant("Address", Some(first)),
                variant("Address", Some(next)),
            ],
        },
    );
    let leaves = raw_i32_owner_leaf_projections(&types, root);
    assert_eq!(leaves.len(), 2);
    assert_eq!(leaves[0].suffix, leaves[1].suffix);
    assert_ne!(leaves[0].ty, leaves[1].ty);
    check_shared_borrow(&mut types, root, 2);
}

#[test]
fn shared_borrow_retains_sibling_after_named_type_resolution_limit() {
    let mut types = TypeCtx::new();
    let a = types.register_named("A".into(), TypeKind::Named("B".into()));
    types.register_named("B".into(), TypeKind::Named("A".into()));
    let raw = CompilerMemoryFieldSpec::RawI32.name();
    let i32_ty = types.i32();
    let pointer = carrier(&mut types, "Pointer", CompilerMemoryType::RawPointer, raw, i32_ty);
    let pair = types.tuple(vec![a, pointer]);
    check_shared_borrow(&mut types, pair, 1);
}

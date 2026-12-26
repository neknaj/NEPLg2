use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::layout::{extend_type_mapping, mapped_type_id};
use crate::resource_primitives::{type_is_owner_token, type_is_raw_pointer};
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::effect_return_owner_type::raw_identity_type_is_structural_owner_carrier;

pub(super) fn type_can_carry_raw_pointer_alias_summary(types: &TypeCtx, ty: TypeId) -> bool {
    contains_pointer(
        PointerUse::AliasSummary,
        types,
        ty,
        &BTreeMap::new(),
        &mut Vec::new(),
    )
}

/// サイズやオフセットを受け取る整数引数は、未証明のポインタを導入しない。
pub(super) fn type_can_carry_checked_pointer_input(types: &TypeCtx, ty: TypeId) -> bool {
    contains_pointer(
        PointerUse::CheckedInput,
        types,
        ty,
        &BTreeMap::new(),
        &mut Vec::new(),
    )
}

#[derive(Clone, Copy)]
enum PointerUse {
    /// raw アドレスを保持する整数も対象に含め、所有者の内部表現は外部に公開しない。
    AliasSummary,
    /// 検査対象のポインタと、その取得元の所有者を含む引数を追跡する。
    CheckedInput,
}

fn contains_pointer(
    usage: PointerUse,
    types: &TypeCtx,
    ty: TypeId,
    mapping: &BTreeMap<TypeId, TypeId>,
    seen: &mut Vec<TypeId>,
) -> bool {
    let resolved = mapped_type_id(types, ty, mapping);
    if type_is_raw_pointer(types, resolved) {
        return true;
    }
    if type_is_owner_token(types, resolved) {
        return matches!(usage, PointerUse::CheckedInput);
    }
    if matches!(usage, PointerUse::AliasSummary)
        && raw_identity_type_is_structural_owner_carrier(types, resolved)
    {
        return false;
    }
    if seen.contains(&resolved) {
        return false;
    }
    seen.push(resolved);
    let result = match types.get_ref(resolved) {
        TypeKind::I32 => matches!(usage, PointerUse::AliasSummary),
        TypeKind::Struct { fields, .. } => fields
            .iter()
            .any(|field| contains_pointer(usage, types, *field, mapping, seen)),
        TypeKind::Enum { variants, .. } => variants.iter().any(|variant| {
            variant
                .payload
                .is_some_and(|payload| contains_pointer(usage, types, payload, mapping, seen))
        }),
        TypeKind::Tuple { items } => items
            .iter()
            .any(|item| contains_pointer(usage, types, *item, mapping, seen)),
        TypeKind::Apply { base, args } => {
            let base = types.resolve_named_type_id(*base);
            match types.get_ref(base) {
                TypeKind::Struct {
                    type_params,
                    fields,
                    ..
                } => {
                    let nested_mapping = extend_type_mapping(types, mapping, type_params, args);
                    fields
                        .iter()
                        .any(|field| contains_pointer(usage, types, *field, &nested_mapping, seen))
                }
                TypeKind::Enum {
                    type_params,
                    variants,
                    ..
                } => {
                    let nested_mapping = extend_type_mapping(types, mapping, type_params, args);
                    variants.iter().any(|variant| {
                        variant.payload.is_some_and(|payload| {
                            contains_pointer(usage, types, payload, &nested_mapping, seen)
                        })
                    })
                }
                TypeKind::Tuple { items } => items
                    .iter()
                    .any(|item| contains_pointer(usage, types, *item, mapping, seen)),
                _ => false,
            }
        }
        TypeKind::Reference(target, _) | TypeKind::Box(target) => {
            contains_pointer(usage, types, *target, mapping, seen)
        }
        TypeKind::Named(_) => {
            let named = types.resolve_named_type_id(resolved);
            named != resolved && contains_pointer(usage, types, named, mapping, seen)
        }
        TypeKind::Var(_) => true,
        TypeKind::Unit
        | TypeKind::U8
        | TypeKind::F32
        | TypeKind::Bool
        | TypeKind::Char
        | TypeKind::Str
        | TypeKind::Never
        | TypeKind::Function { .. } => false,
    };
    seen.pop();
    result
}

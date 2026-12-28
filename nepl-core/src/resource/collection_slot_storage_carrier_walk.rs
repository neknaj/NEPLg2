extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::layout::{extend_type_mapping, mapped_type_id};
use crate::resource_primitives::{type_is_owner_token, type_is_raw_pointer};
use crate::source_map::CompilerMemoryType;
use crate::types::{TypeCtx, TypeId, TypeKind};

/// 所有者を特定する場合と、移送元の候補を列挙する場合とで、未束縛の型変数の扱いが異なる。
/// 入れ子の型適用では共通の対応表を引き継ぎ、所有領域の要素型を具体化してから Copy を判定する。
#[derive(Clone, Copy)]
pub(super) enum CarrierQuery {
    OwnsSlots,
    MayCarryStorage,
}

impl CarrierQuery {
    pub(super) fn contains(self, types: &TypeCtx, ty: TypeId) -> bool {
        self.mapped(types, ty, &BTreeMap::new(), &mut Vec::new())
    }

    fn mapped(
        self,
        types: &TypeCtx,
        ty: TypeId,
        mapping: &BTreeMap<TypeId, TypeId>,
        seen: &mut Vec<TypeId>,
    ) -> bool {
        let resolved = mapped_type_id(types, ty, mapping);
        if let Some(value_ty) = direct_owner_token_value_type(types, resolved) {
            let mapped_value_ty = mapped_type_id(types, value_ty, mapping);
            return !types.is_copy(types.resolve_named_type_id(types.resolve_id(mapped_value_ty)));
        }
        if type_is_owner_token(types, resolved) {
            return true;
        }
        if type_is_raw_pointer(types, resolved) {
            return false;
        }
        if seen.contains(&resolved) {
            return false;
        }
        seen.push(resolved);
        let result = match types.get_ref(resolved) {
            TypeKind::Struct { fields, .. } => fields
                .iter()
                .any(|field| self.mapped(types, *field, mapping, seen)),
            TypeKind::Enum { variants, .. } => variants.iter().any(|variant| {
                variant
                    .payload
                    .is_some_and(|payload| self.mapped(types, payload, mapping, seen))
            }),
            TypeKind::Tuple { items } => items
                .iter()
                .any(|item| self.mapped(types, *item, mapping, seen)),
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
                            .any(|field| self.mapped(types, *field, &nested_mapping, seen))
                    }
                    TypeKind::Enum {
                        type_params,
                        variants,
                        ..
                    } => {
                        let nested_mapping = extend_type_mapping(types, mapping, type_params, args);
                        variants.iter().any(|variant| {
                            variant.payload.is_some_and(|payload| {
                                self.mapped(types, payload, &nested_mapping, seen)
                            })
                        })
                    }
                    TypeKind::Tuple { items } => items
                        .iter()
                        .any(|item| self.mapped(types, *item, mapping, seen)),
                    _ => false,
                }
            }
            TypeKind::Box(target) => self.mapped(types, *target, mapping, seen),
            TypeKind::Named(_) => {
                let named = types.resolve_named_type_id(resolved);
                named != resolved && self.mapped(types, named, mapping, seen)
            }
            TypeKind::Reference(_, _)
            | TypeKind::Unit
            | TypeKind::I32
            | TypeKind::U8
            | TypeKind::F32
            | TypeKind::Bool
            | TypeKind::Char
            | TypeKind::Str
            | TypeKind::Never
            | TypeKind::Function { .. } => false,
            TypeKind::Var(variable) => variable
                .binding
                .map_or(matches!(self, Self::MayCarryStorage), |ty| {
                    self.mapped(types, ty, mapping, seen)
                }),
        };
        seen.pop();
        result
    }
}
fn direct_owner_token_value_type(types: &TypeCtx, ty: TypeId) -> Option<TypeId> {
    let resolved = types.resolve_named_type_id(types.resolve_id(ty));
    let TypeKind::Apply { base, args } = types.get_ref(resolved) else {
        return None;
    };
    if args.len() != 1 {
        return None;
    }
    let base = types.resolve_named_type_id(*base);
    (types.compiler_memory_type(base) == Some(CompilerMemoryType::OwnerToken)).then_some(args[0])
}

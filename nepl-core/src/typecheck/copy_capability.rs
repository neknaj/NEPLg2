use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::resource_primitives::{compiler_memory_type_of_type, type_is_owner_token};
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::model::{RestrictedStructConstructor, StructConstructorPolicy, StructInfo};

fn owns_storage(policy: StructConstructorPolicy) -> bool {
    matches!(
        policy,
        StructConstructorPolicy::OwnerBackedAggregateBoundaryOnly
            | StructConstructorPolicy::RawMemoryBoundaryOnly(RestrictedStructConstructor::OwnerToken)
    )
}

/// 構造体の宣言元でのみ、別の構造体を一つの値として格納し、取り出せる。
/// 外部の型情報を取り込んだ位置は、その構造体を宣言した位置として扱わない。
pub(super) fn local_struct_definition(
    ctx: &TypeCtx,
    structs: &BTreeMap<String, StructInfo>,
    ty: TypeId,
    span: Span,
) -> bool {
    let base = nominal_base(ctx, ty);
    let TypeKind::Struct { name, .. } = ctx.get_ref(base) else {
        return false;
    };
    structs.get(name).is_some_and(|info| {
        info.declared_in_source && info.span.file_id == span.file_id && info.ty == base
    })
}

/// 構造体を一つの値として移動するとき、内部の領域は公開されない。
/// 列挙型のペイロードとタプルは分解できるため、直接取り出せる値を検査する。
pub(super) fn is_complete_aggregate_value(ctx: &TypeCtx, ty: TypeId) -> bool {
    fn complete(ctx: &TypeCtx, ty: TypeId, seen: &mut Vec<TypeId>) -> bool {
        let ty = ctx.resolve_named_type_id(ty);
        if compiler_memory_type_of_type(ctx, ty).is_some() {
            return false;
        }
        if seen.contains(&ty) {
            return true;
        }
        seen.push(ty);
        let result = match ctx.get_ref(ty) {
            TypeKind::Apply { base, args } => {
                complete(ctx, *base, seen)
                    && (matches!(
                        ctx.get_ref(ctx.resolve_named_type_id(*base)),
                        TypeKind::Struct { .. }
                    ) || args.iter().all(|arg| complete(ctx, *arg, seen)))
            }
            TypeKind::Tuple { items } => items.iter().all(|item| complete(ctx, *item, seen)),
            TypeKind::Enum { variants, .. } => variants.iter().all(|variant| {
                variant
                    .payload
                    .is_none_or(|payload| complete(ctx, payload, seen))
            }),
            _ => true,
        };
        seen.pop();
        result
    }
    complete(ctx, ty, &mut Vec::new())
}

fn nominal_base(ctx: &TypeCtx, ty: TypeId) -> TypeId {
    let ty = ctx.resolve_named_type_id(ty);
    match ctx.get_ref(ty) {
        TypeKind::Apply { base, .. } => ctx.resolve_named_type_id(*base),
        _ => ty,
    }
}

pub(super) fn mark_owner_backed_aggregate_constructor_policies(
    ctx: &TypeCtx,
    structs: &mut BTreeMap<String, StructInfo>,
) {
    loop {
        let owner_backed = structs
            .iter()
            .filter_map(|(name, info)| {
                (info.constructor_policy == StructConstructorPolicy::Public
                    && info
                        .fields
                        .iter()
                        .any(|field| target_contains_owner_backed_aggregate(ctx, structs, *field)))
                .then(|| name.clone())
            })
            .collect::<Vec<_>>();

        if owner_backed.is_empty() {
            break;
        }

        for name in owner_backed {
            if let Some(info) = structs.get_mut(&name) {
                info.constructor_policy = StructConstructorPolicy::OwnerBackedAggregateBoundaryOnly;
            }
        }
    }
}

pub(super) fn target_contains_owner_backed_aggregate(
    ctx: &TypeCtx,
    structs: &BTreeMap<String, StructInfo>,
    ty: TypeId,
) -> bool {
    target_contains_owner_backed_aggregate_mapped(
        ctx,
        structs,
        ty,
        &TypeArguments::default(),
        &mut Vec::new(),
    )
}

fn target_contains_owner_backed_aggregate_mapped(
    ctx: &TypeCtx,
    structs: &BTreeMap<String, StructInfo>,
    ty: TypeId,
    mapping: &TypeArguments<'_>,
    seen: &mut Vec<TypeId>,
) -> bool {
    if let Some((arg, outer)) = mapping.lookup(ty) {
        return target_contains_owner_backed_aggregate_mapped(ctx, structs, arg, outer, seen);
    }

    if type_is_owner_token(ctx, ty) {
        return true;
    }

    let resolved = ctx.resolve_id(ty);
    if resolved != ty {
        if let Some((arg, outer)) = mapping.lookup(resolved) {
            return target_contains_owner_backed_aggregate_mapped(ctx, structs, arg, outer, seen);
        }
    }
    if seen.contains(&resolved) {
        return false;
    }
    seen.push(resolved);

    let contains = match ctx.get_ref(resolved) {
        TypeKind::Apply { base, args } => {
            target_apply_contains_owner_backed_aggregate(ctx, structs, *base, args, mapping, seen)
        }
        TypeKind::Named(_) => {
            let named = ctx.resolve_named_type_id(resolved);
            named != resolved
                && target_contains_owner_backed_aggregate_mapped(ctx, structs, named, mapping, seen)
        }
        TypeKind::Struct { name, fields, .. } => {
            structs.get(name).is_some_and(|info| {
                ctx.same_type(info.ty, resolved)
                    && owns_storage(info.constructor_policy)
            }) || fields.iter().any(|field| {
                target_contains_owner_backed_aggregate_mapped(ctx, structs, *field, mapping, seen)
            })
        }
        TypeKind::Enum { variants, .. } => variants.iter().any(|variant| {
            variant.payload.is_some_and(|payload| {
                target_contains_owner_backed_aggregate_mapped(ctx, structs, payload, mapping, seen)
            })
        }),
        TypeKind::Tuple { items } => items.iter().any(|item| {
            target_contains_owner_backed_aggregate_mapped(ctx, structs, *item, mapping, seen)
        }),
        TypeKind::Box(inner) => {
            target_contains_owner_backed_aggregate_mapped(ctx, structs, *inner, mapping, seen)
        }
        TypeKind::Unit
        | TypeKind::I32
        | TypeKind::U8
        | TypeKind::F32
        | TypeKind::Bool
        | TypeKind::Char
        | TypeKind::Str
        | TypeKind::Never
        | TypeKind::Function { .. }
        | TypeKind::Var(_)
        | TypeKind::Reference(_, _) => false,
    };

    seen.pop();
    contains
}

fn target_apply_contains_owner_backed_aggregate(
    ctx: &TypeCtx,
    structs: &BTreeMap<String, StructInfo>,
    base: TypeId,
    args: &[TypeId],
    mapping: &TypeArguments<'_>,
    seen: &mut Vec<TypeId>,
) -> bool {
    let resolved_base = ctx.resolve_id(base);
    match ctx.get_ref(resolved_base) {
        TypeKind::Struct {
            name,
            type_params,
            fields,
            ..
        } => {
            if structs.get(name).is_some_and(|info| {
                ctx.same_type(info.ty, resolved_base)
                    && owns_storage(info.constructor_policy)
            }) {
                return true;
            }
            let scoped_mapping = TypeArguments {
                parameters: type_params,
                arguments: args,
                outer: Some(mapping),
            };
            fields.iter().any(|field| {
                target_contains_owner_backed_aggregate_mapped(
                    ctx,
                    structs,
                    *field,
                    &scoped_mapping,
                    seen,
                )
            })
        }
        TypeKind::Enum {
            type_params,
            variants,
            ..
        } => {
            let scoped_mapping = TypeArguments {
                parameters: type_params,
                arguments: args,
                outer: Some(mapping),
            };
            variants.iter().any(|variant| {
                variant.payload.is_some_and(|payload| {
                    target_contains_owner_backed_aggregate_mapped(
                        ctx,
                        structs,
                        payload,
                        &scoped_mapping,
                        seen,
                    )
                })
            })
        }
        _ => {
            target_contains_owner_backed_aggregate_mapped(ctx, structs, base, mapping, seen)
                || args.iter().any(|arg| {
                    target_contains_owner_backed_aggregate_mapped(ctx, structs, *arg, mapping, seen)
                })
        }
    }
}

/// 型引数は型適用の外側で解釈する。同じ型変数が仮引数と実引数に現れる場合も、
/// 参照ごとに一段外側へ進むため、T の T への置換や変数の交換は循環しない。
#[derive(Default)]
struct TypeArguments<'a> {
    parameters: &'a [TypeId],
    arguments: &'a [TypeId],
    outer: Option<&'a Self>,
}

impl TypeArguments<'_> {
    fn lookup(&self, ty: TypeId) -> Option<(TypeId, &Self)> {
        let mut scope = self;
        while let Some(outer) = scope.outer {
            if let Some(i) = scope.parameters.iter().position(|param| *param == ty) {
                return scope.arguments.get(i).map(|&arg| (arg, outer));
            }
            scope = outer;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Visibility;
    use crate::typecheck::struct_shape::StructConstructorShape;
    use alloc::vec;

    #[test]
    fn generic_owner_fields_use_the_enclosing_type_arguments() {
        let mut ctx = TypeCtx::new();
        let mut structs = BTreeMap::new();
        let owner = ctx.register_named(
            String::from("Owned"),
            TypeKind::Struct {
                name: String::from("Owned"),
                type_params: vec![],
                fields: vec![],
                field_names: vec![],
            },
        );
        structs.insert(
            String::from("Owned"),
            StructInfo {
                ty: owner,
                visibility: Visibility::Pub,
                span: Span::dummy(),
                type_params: vec![],
                fields: vec![],
                field_names: vec![],
                declared_in_source: true,
                constructor_shape: StructConstructorShape::FieldList,
                constructor_policy: StructConstructorPolicy::OwnerBackedAggregateBoundaryOnly,
            },
        );
        let a = ctx.fresh_var(None);
        let b = ctx.fresh_var(None);
        let head = ctx.register_named(
            String::from("Head"),
            TypeKind::Struct {
                name: String::from("Head"),
                type_params: vec![a, b],
                fields: vec![a],
                field_names: vec![String::from("first")],
            },
        );
        let same = ctx.apply(head, vec![a, b]);
        let swap = ctx.apply(head, vec![b, a]);
        let stored = ctx.apply(head, vec![owner, ctx.i32()]);
        let unused = ctx.apply(head, vec![ctx.i32(), owner]);
        let nested = ctx.apply(head, vec![stored, ctx.i32()]);
        let phantom = ctx.apply(head, vec![unused, owner]);
        for (ty, expected) in [
            (same, false),
            (swap, false),
            (stored, true),
            (unused, false),
            (nested, true),
            (phantom, false),
        ] {
            assert_eq!(
                target_contains_owner_backed_aggregate(&ctx, &structs, ty),
                expected,
                "type {ty:?}"
            );
        }
    }
}

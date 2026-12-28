use alloc::collections::BTreeMap;
use crate::layout::{extend_type_mapping, mapped_type_id};
use crate::types::{TypeCtx, TypeId, TypeKind};

pub(super) fn type_contains_unbound_var(types: &TypeCtx, ty: TypeId) -> bool {
    type_contains_unbound_var_inner(types, ty, &mut [ty; 33], 0)
}

/// 型引数に親の型が再出現しても、他のフィールドに未束縛変数が残る場合がある。
/// その枝だけで循環を処理し、兄弟の型は引き続き検査する。
fn type_contains_unbound_var_inner(
    types: &TypeCtx,
    ty: TypeId,
    active: &mut [TypeId],
    depth: usize,
) -> bool {
    if active[..depth].contains(&ty) {
        return !finite_storage(types, ty, &BTreeMap::new(), &mut [ty; 33], 0);
    }
    if depth == active.len() {
        return true;
    }
    active[depth] = ty;
    let mut visit = |ty| type_contains_unbound_var_inner(types, ty, active, depth + 1);
    match types.get_ref(ty) {
        TypeKind::Var(var) => var
            .binding
            .map(|binding| visit(binding))
            .unwrap_or(true),
        TypeKind::Apply { args, .. } => args
            .iter()
            .any(|arg| visit(*arg)),
        TypeKind::Enum {
            type_params,
            variants,
            ..
        } => {
            type_params
                .iter()
                .any(|ty| visit(*ty))
                || variants.iter().any(|variant| {
                    variant
                        .payload
                        .is_some_and(|ty| visit(ty))
                })
        }
        TypeKind::Struct {
            type_params,
            fields,
            ..
        } => {
            type_params
                .iter()
                .any(|ty| visit(*ty))
                || fields
                    .iter()
                    .any(|ty| visit(*ty))
        }
        TypeKind::Tuple { items } => items
            .iter()
            .any(|ty| visit(*ty)),
        TypeKind::Function {
            type_params,
            params,
            result,
            ..
        } => {
            type_params
                .iter()
                .any(|ty| visit(*ty))
                || params
                    .iter()
                    .any(|ty| visit(*ty))
                || visit(*result)
        }
        TypeKind::Box(inner) | TypeKind::Reference(inner, _) => {
            visit(*inner)
        }
        TypeKind::Unit
        | TypeKind::I32
        | TypeKind::U8
        | TypeKind::F32
        | TypeKind::Bool
        | TypeKind::Char
        | TypeKind::Str
        | TypeKind::Never
        | TypeKind::Named(_) => false,
    }
}

/// 型引数の循環と格納領域の循環を区別する。型適用の実引数は本体のフィールドに
/// 代入した位置だけをたどる。参照先や、格納領域を持たない型引数は展開しない。
fn finite_storage(
    types: &TypeCtx,
    ty: TypeId,
    mapping: &BTreeMap<TypeId, TypeId>,
    path: &mut [TypeId],
    depth: usize,
) -> bool {
    let ty = mapped_type_id(types, ty, mapping);
    if depth == path.len() || path[..depth].contains(&ty) {
        return false;
    }
    path[depth] = ty;
    let nested;
    let (kind, mapping) = match types.get_ref(ty) {
        TypeKind::Apply { base, args } => {
            let base_id = types.resolve_named_type_id(*base);
            let base = types.get_ref(base_id);
            let params = match base {
                TypeKind::Struct { type_params, .. } | TypeKind::Enum { type_params, .. } => type_params,
                TypeKind::Tuple { .. } => return finite_storage(types, base_id, mapping, path, depth + 1),
                _ => return false,
            };
            if params.len() != args.len() {
                return false;
            }
            nested = extend_type_mapping(types, mapping, params, args);
            (base, &nested)
        }
        kind => (kind, mapping),
    };
    let mut visit = |ty| finite_storage(types, ty, mapping, path, depth + 1);
    match kind {
        TypeKind::Struct { fields, .. } | TypeKind::Tuple { items: fields } => {
            fields.iter().all(|field| visit(*field))
        }
        TypeKind::Enum { variants, .. } => {
            variants.iter().filter_map(|variant| variant.payload).all(visit)
        }
        TypeKind::Var(_) => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;
    use super::*;

    #[test]
    fn recursive_type_argument_is_closed_only_after_all_fields_are_bound() {
        let mut types = TypeCtx::new();
        let node = types.register_named("Node".into(), TypeKind::Named("Node".into()));
        let parameter = types.fresh_var(None);
        let reference = types.reference(parameter, false);
        let link = types.register_named("Link".into(), TypeKind::Struct {
            name: "Link".into(),
            type_params: vec![parameter],
            fields: vec![reference],
            field_names: vec!["target".into()],
        });
        let child = types.apply(link, vec![node]);
        let value = types.fresh_var(None);
        types.register_named("Node".into(), TypeKind::Struct {
            name: "Node".into(),
            type_params: vec![],
            fields: vec![child, value],
            field_names: vec!["child".into(), "value".into()],
        });
        assert!(type_contains_unbound_var(&types, node));
        let int = types.i32();
        types.unify(value, int).unwrap();
        assert!(!type_contains_unbound_var(&types, node));
        assert_eq!(crate::layout::storage_size_bytes(&types, node), 8);
    }

    #[test]
    fn direct_recursive_storage_does_not_request_a_concrete_size() {
        let mut types = TypeCtx::new();
        let node = types.register_named("Node".into(), TypeKind::Named("Node".into()));
        types.register_named("Node".into(), TypeKind::Struct {
            name: "Node".into(),
            type_params: vec![],
            fields: vec![node],
            field_names: vec!["child".into()],
        });
        assert!(type_contains_unbound_var(&types, node));
    }
}

use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId, TypeKind};

/// フィールドの型に含まれる型変数を、構造体の型引数に対応させる。
/// 関数型の引数と戻り値にも構造体の型変数が現れる。
pub(super) fn field_type_matches_result(
    types: &TypeCtx,
    owner_ty: TypeId,
    field_ty: TypeId,
    result_ty: TypeId,
) -> bool {
    if types.same_type(field_ty, result_ty) {
        return true;
    }
    let owner = types.resolve_named_type_id(types.resolve_id(owner_ty));
    let TypeKind::Apply { base, args } = types.get_ref(owner) else {
        return type_pattern_matches_result(types, field_ty, result_ty, None, &mut Vec::new());
    };
    let base = types.resolve_named_type_id(types.resolve_id(*base));
    let TypeKind::Struct { type_params, .. } = types.get_ref(base) else {
        return type_pattern_matches_result(types, field_ty, result_ty, None, &mut Vec::new());
    };
    type_params.len() == args.len()
        && type_pattern_matches_result(
            types,
            field_ty,
            result_ty,
            Some((type_params, args)),
            &mut Vec::new(),
        )
}

pub(super) fn type_pattern_matches(types: &TypeCtx, pattern_ty: TypeId, result_ty: TypeId) -> bool {
    types.same_type(pattern_ty, result_ty)
        || type_pattern_matches_result(types, pattern_ty, result_ty, None, &mut Vec::new())
}

fn type_pattern_matches_result(
    types: &TypeCtx,
    pattern_ty: TypeId,
    result_ty: TypeId,
    bindings: Option<(&[TypeId], &[TypeId])>,
    seen: &mut Vec<(TypeId, TypeId)>,
) -> bool {
    let pattern_ty = types.resolve_named_type_id(types.resolve_id(pattern_ty));
    let result_ty = types.resolve_named_type_id(types.resolve_id(result_ty));
    if let Some((params, args)) = bindings {
        if let Some(index) = params
            .iter()
            .position(|param| types.resolve_id(*param) == pattern_ty)
        {
            return types.same_type(args[index], result_ty);
        }
    }
    if pattern_ty == result_ty || seen.contains(&(pattern_ty, result_ty)) {
        return true;
    }
    seen.push((pattern_ty, result_ty));
    let mut matches = |a, b| type_pattern_matches_result(types, a, b, bindings, seen);
    let compatible = match (types.get_ref(pattern_ty), types.get_ref(result_ty)) {
        (TypeKind::Var(var), _) if var.binding.is_none() => true,
        (_, TypeKind::Var(var)) if var.binding.is_none() => true,
        (TypeKind::Var(var), _) => var.binding.is_some_and(|ty| matches(ty, result_ty)),
        (_, TypeKind::Var(var)) => var.binding.is_some_and(|ty| matches(pattern_ty, ty)),
        (
            TypeKind::Apply { base, args },
            TypeKind::Apply {
                base: result_base,
                args: result_args,
            },
        ) => {
            args.len() == result_args.len()
                && matches(*base, *result_base)
                && args.iter().zip(result_args).all(|(a, b)| matches(*a, *b))
        }
        (TypeKind::Box(a), TypeKind::Box(b)) => matches(*a, *b),
        (TypeKind::Reference(a, ma), TypeKind::Reference(b, mb)) => ma == mb && matches(*a, *b),
        (TypeKind::Tuple { items: a }, TypeKind::Tuple { items: b }) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| matches(*a, *b))
        }
        (
            TypeKind::Function {
                type_params: ta,
                params: pa,
                result: ra,
                effect: ea,
            },
            TypeKind::Function {
                type_params: tb,
                params: pb,
                result: rb,
                effect: eb,
            },
        ) if bindings.is_some() => {
            ea == eb
                && ta.len() == tb.len()
                && pa.len() == pb.len()
                && ta.iter().zip(tb).all(|(a, b)| matches(*a, *b))
                && pa.iter().zip(pb).all(|(a, b)| matches(*a, *b))
                && matches(*ra, *rb)
        }
        _ => false,
    };
    seen.pop();
    compatible
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Effect;
    use alloc::vec;

    #[test]
    fn callback_fields_use_the_owners_type_arguments_and_the_declared_effect() {
        let mut types = TypeCtx::new();
        let input = types.fresh_var(None);
        let output = types.fresh_var(None);
        let field = types.function(vec![], vec![input], output, Effect::Pure);
        let base = types.register_named(
            "Adapter".into(),
            TypeKind::Struct {
                name: "Adapter".into(),
                type_params: vec![input, output],
                fields: vec![field],
                field_names: vec!["transform".into()],
            },
        );
        let i = types.i32();
        let b = types.bool();
        let owner = types.apply(base, vec![i, b]);
        let mut accepts = |params, result, effect| {
            let actual = types.function(vec![], params, result, effect);
            field_type_matches_result(&types, owner, field, actual)
        };
        assert!(accepts(vec![i], b, Effect::Pure));
        assert!(!accepts(vec![i], b, Effect::Impure));
        assert!(!accepts(vec![b], b, Effect::Pure));
        assert!(!accepts(vec![i], i, Effect::Pure));
        assert!(!accepts(vec![i, i], b, Effect::Pure));
    }
}

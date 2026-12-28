use crate::ast::Effect;
use crate::hir::selected_definitions::single_return;
use crate::hir::{FuncRef, HirExprKind};
use crate::intrinsic_kinds::CoreIntrinsicKind;
use crate::types::{TypeId, TypeKind};

use super::lower::LoweringEnvironment;
use super::model::ResourceExprKind;
use super::type_var::type_contains_unbound_var;

pub(super) fn layout_expr_from_callee(
    callee: &FuncRef,
    env: &LoweringEnvironment,
) -> Option<ResourceExprKind> {
    let FuncRef::User(_, actual, _) = callee else { return None };
    let function = env.function(callee)?;
    if function.effect != Effect::Pure || function.raw_memory_op.is_some()
        || env.types.resolve_id(function.result) != env.types.i32()
    {
        return None;
    }
    let value = single_return(function)?;
    let HirExprKind::Intrinsic { name, type_args, args } = &value.kind else { return None };
    let [ty] = type_args.as_slice() else { return None };
    if !args.is_empty() || env.types.resolve_id(value.ty) != env.types.i32() {
        return None;
    }

    // 単相化前には、本体の intrinsic が参照した型変数に対応する実引数を使う。
    // 固定した型や、単相化によって具体化済みの型はそのまま評価する。
    let ty = if !actual.is_empty() && type_contains_unbound_var(env.types, *ty) {
        let TypeKind::Function { type_params, .. } = env.types.get_ref(function.func_ty)
        else { return None };
        if type_params.len() != actual.len() {
            return None;
        }
        let index = type_params.iter()
            .position(|p| env.types.resolve_id(*p) == env.types.resolve_id(*ty))?;
        actual[index]
    } else {
        *ty
    };
    let kind = CoreIntrinsicKind::from_intrinsic_name(name)?;
    if type_contains_unbound_var(env.types, ty) {
        // 単相化前でも、どの要素型のサイズを使ったかは確定している。
        return (kind == CoreIntrinsicKind::SizeOf).then_some(ResourceExprKind::LayoutSizeOf(ty));
    }
    kind.layout_i32_value(env.types, &[ty]).map(ResourceExprKind::LiteralI32)
}

pub(super) fn layout_intrinsic_i32_value(
    name: &str,
    type_args: &[TypeId],
    env: &LoweringEnvironment,
) -> Option<i32> {
    if type_args
        .iter()
        .any(|ty| type_contains_unbound_var(env.types, *ty))
    {
        return None;
    }
    let kind = CoreIntrinsicKind::from_intrinsic_name(name)?;
    kind.layout_i32_value(env.types, type_args)
}

pub(super) fn size_of_type_arg(name: &str, type_args: &[TypeId]) -> Option<TypeId> {
    if CoreIntrinsicKind::from_intrinsic_name(name) != Some(CoreIntrinsicKind::SizeOf) {
        return None;
    }
    let [ty] = type_args else {
        return None;
    };
    Some(*ty)
}

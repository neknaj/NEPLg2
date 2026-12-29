use alloc::format;
use alloc::vec::Vec;

use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{FuncRef, HirBlock, HirBody, HirExpr, HirExprKind, HirFunction};
use crate::runtime_helpers::helper_base_name;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::diagnostics::type_error;
use super::layout_query;
use super::type_expr::undeclared_type_name;

pub(super) fn resolve_type_ids_in_function(ctx: &TypeCtx, function: &mut HirFunction) {
    function.func_ty = ctx.resolve_id(function.func_ty);
    function.result = ctx.resolve_id(function.result);
    for param in &mut function.params {
        param.ty = ctx.resolve_id(param.ty);
    }
    match &mut function.body {
        HirBody::Block(block) => resolve_type_ids_in_block(ctx, block),
        HirBody::Wasm(_) | HirBody::LlvmIr(_) => {}
    }
}

pub(super) fn resolve_type_ids_in_block(ctx: &TypeCtx, block: &mut HirBlock) {
    block.ty = ctx.resolve_id(block.ty);
    for line in &mut block.lines {
        resolve_type_ids_in_expr(ctx, &mut line.expr);
    }
}

pub(super) fn resolve_type_ids_in_expr(ctx: &TypeCtx, expr: &mut HirExpr) {
    let mut pending = Vec::new();
    pending.push(expr);
    while let Some(expr) = pending.pop() {
        expr.ty = ctx.resolve_id(expr.ty);
        match &mut expr.kind {
            HirExprKind::Call { callee, args } => {
                match callee {
                    FuncRef::User(_, type_args, _) => {
                        for ty in type_args {
                            *ty = ctx.resolve_id(*ty);
                        }
                    }
                    FuncRef::Trait {
                        application,
                        self_ty,
                        ..
                    } => {
                        for ty in &mut application.args {
                            *ty = ctx.resolve_id(*ty);
                        }
                        *self_ty = ctx.resolve_id(*self_ty);
                    }
                    FuncRef::Builtin(_) => {}
                }
                for arg in args {
                    pending.push(arg);
                }
            }
            HirExprKind::CallIndirect {
                callee,
                params,
                result,
                effect: _,
                args,
            } => {
                pending.push(callee);
                for ty in params {
                    *ty = ctx.resolve_id(*ty);
                }
                *result = ctx.resolve_id(*result);
                for arg in args {
                    pending.push(arg);
                }
            }
            HirExprKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                pending.push(cond);
                pending.push(then_branch);
                pending.push(else_branch);
            }
            HirExprKind::While { cond, body } => {
                pending.push(cond);
                pending.push(body);
            }
            HirExprKind::Match { scrutinee, arms } => {
                pending.push(scrutinee);
                for arm in arms {
                    pending.push(&mut arm.body);
                }
            }
            HirExprKind::Block(block) => {
                block.ty = ctx.resolve_id(block.ty);
                for line in &mut block.lines {
                    pending.push(&mut line.expr);
                }
            }
            HirExprKind::Let { value, .. }
            | HirExprKind::Set { value, .. }
            | HirExprKind::AddrOf(value)
            | HirExprKind::Deref(value) => pending.push(value),
            HirExprKind::TupleConstruct { items } | HirExprKind::Intrinsic { args: items, .. } => {
                for item in items {
                    pending.push(item);
                }
            }
            HirExprKind::EnumConstruct {
                type_args, payload, ..
            } => {
                for ty in type_args {
                    *ty = ctx.resolve_id(*ty);
                }
                if let Some(payload) = payload {
                    pending.push(payload);
                }
            }
            HirExprKind::StructConstruct {
                type_args, fields, ..
            } => {
                for ty in type_args {
                    *ty = ctx.resolve_id(*ty);
                }
                for field in fields {
                    pending.push(field);
                }
            }
            HirExprKind::FnValue(identity) | HirExprKind::MemoizedFunctionValue(identity) => {
                identity.function_ty = ctx.resolve_id(identity.function_ty);
                for ty in &mut identity.type_args {
                    *ty = ctx.resolve_id(*ty);
                }
            }
            HirExprKind::Var(_)
            | HirExprKind::Unit
            | HirExprKind::LiteralI32(_)
            | HirExprKind::LiteralI64(_)
            | HirExprKind::LiteralF32(_)
            | HirExprKind::LiteralBool(_)
            | HirExprKind::LiteralStr(_)
            | HirExprKind::Drop { .. } => {}
        }
    }
}

pub(super) fn unresolved_generic_call_type_arg_diagnostics(
    ctx: &TypeCtx,
    function: &HirFunction,
) -> Vec<Diagnostic> {
    let allowed = function_type_params(ctx, function.func_ty);
    let mut diagnostics = Vec::new();
    if let HirBody::Block(block) = &function.body {
        unresolved_generic_call_type_arg_diagnostics_in_block(
            ctx,
            block,
            &allowed,
            &mut diagnostics,
        );
    }
    diagnostics
}

fn function_type_params(ctx: &TypeCtx, func_ty: TypeId) -> Vec<TypeId> {
    match ctx.get(func_ty) {
        TypeKind::Function { type_params, .. } => type_params
            .into_iter()
            .map(|ty| ctx.resolve_id(ty))
            .collect(),
        _ => Vec::new(),
    }
}

fn unresolved_generic_call_type_arg_diagnostics_in_block(
    ctx: &TypeCtx,
    block: &HirBlock,
    allowed: &[TypeId],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for line in &block.lines {
        unresolved_generic_call_type_arg_diagnostics_in_expr(ctx, &line.expr, allowed, diagnostics);
    }
}

pub(super) fn unresolved_generic_call_type_arg_diagnostics_in_expr(
    ctx: &TypeCtx,
    expr: &HirExpr,
    allowed: &[TypeId],
    diagnostics: &mut Vec<Diagnostic>,
) {
    match &expr.kind {
        HirExprKind::Call { callee, args } => {
            if let FuncRef::User(name, type_args, _) = callee {
                diagnostics.extend(unresolved_argument_error(
                    ctx, expr, name, type_args, allowed,
                ));
            }
            for arg in args {
                unresolved_generic_call_type_arg_diagnostics_in_expr(
                    ctx,
                    arg,
                    allowed,
                    diagnostics,
                );
            }
        }
        HirExprKind::CallIndirect {
            callee,
            args,
            params: _,
            result: _,
            effect: _,
        } => {
            unresolved_generic_call_type_arg_diagnostics_in_expr(ctx, callee, allowed, diagnostics);
            for arg in args {
                unresolved_generic_call_type_arg_diagnostics_in_expr(
                    ctx,
                    arg,
                    allowed,
                    diagnostics,
                );
            }
        }
        HirExprKind::If {
            cond,
            then_branch,
            else_branch,
        } => {
            unresolved_generic_call_type_arg_diagnostics_in_expr(ctx, cond, allowed, diagnostics);
            unresolved_generic_call_type_arg_diagnostics_in_expr(
                ctx,
                then_branch,
                allowed,
                diagnostics,
            );
            unresolved_generic_call_type_arg_diagnostics_in_expr(
                ctx,
                else_branch,
                allowed,
                diagnostics,
            );
        }
        HirExprKind::While { cond, body } => {
            unresolved_generic_call_type_arg_diagnostics_in_expr(ctx, cond, allowed, diagnostics);
            unresolved_generic_call_type_arg_diagnostics_in_expr(ctx, body, allowed, diagnostics);
        }
        HirExprKind::Match { scrutinee, arms } => {
            unresolved_generic_call_type_arg_diagnostics_in_expr(
                ctx,
                scrutinee,
                allowed,
                diagnostics,
            );
            for arm in arms {
                unresolved_generic_call_type_arg_diagnostics_in_expr(
                    ctx,
                    &arm.body,
                    allowed,
                    diagnostics,
                );
            }
        }
        HirExprKind::Block(block) => {
            unresolved_generic_call_type_arg_diagnostics_in_block(ctx, block, allowed, diagnostics);
        }
        HirExprKind::Let { value, .. }
        | HirExprKind::Set { value, .. }
        | HirExprKind::AddrOf(value)
        | HirExprKind::Deref(value) => {
            unresolved_generic_call_type_arg_diagnostics_in_expr(ctx, value, allowed, diagnostics);
        }
        HirExprKind::TupleConstruct { items } | HirExprKind::Intrinsic { args: items, .. } => {
            for item in items {
                unresolved_generic_call_type_arg_diagnostics_in_expr(
                    ctx,
                    item,
                    allowed,
                    diagnostics,
                );
            }
        }
        HirExprKind::EnumConstruct { payload, .. } => {
            if let Some(payload) = payload {
                unresolved_generic_call_type_arg_diagnostics_in_expr(
                    ctx,
                    payload,
                    allowed,
                    diagnostics,
                );
            }
        }
        HirExprKind::StructConstruct { fields, .. } => {
            for field in fields {
                unresolved_generic_call_type_arg_diagnostics_in_expr(
                    ctx,
                    field,
                    allowed,
                    diagnostics,
                );
            }
        }
        HirExprKind::FnValue(identity) | HirExprKind::MemoizedFunctionValue(identity) => {
            diagnostics.extend(unresolved_argument_error(
                ctx,
                expr,
                &identity.symbol,
                &identity.type_args,
                allowed,
            ));
        }
        HirExprKind::Var(_)
        | HirExprKind::Unit
        | HirExprKind::LiteralI32(_)
        | HirExprKind::LiteralI64(_)
        | HirExprKind::LiteralF32(_)
        | HirExprKind::LiteralBool(_)
        | HirExprKind::LiteralStr(_)
        | HirExprKind::Drop { .. } => {}
    }
}

/// 型引数が現れる箇所だけを注釈の候補とする。呼び出し側から選べない型引数は
/// 戻り値の型や関数型を注釈しても決まらない。
fn unresolved_argument_error(
    ctx: &TypeCtx,
    expr: &HirExpr,
    symbol: &str,
    type_args: &[TypeId],
    allowed: &[TypeId],
) -> Option<Diagnostic> {
    let missing = type_args.iter().find_map(|&ty| {
        find_type_component(ctx, ty, &|id| match ctx.get_ref(id) {
            TypeKind::Named(_) => undeclared_type_name(ctx, id).is_some(),
            TypeKind::Var(_) => is_unbound(ctx, id, allowed),
            _ => false,
        })
    })?;
    let code = TypeDiagnosticCode::GenericTypeArgsUnresolved;
    if let Some(name) = undeclared_type_name(ctx, missing) {
        return Some(
            type_error(
                code,
                format!("unknown type `{name}` in this type argument"),
                expr.span,
            )
            .with_help(format!(
                "declare or import `{name}` before using it as a type argument"
            )),
        );
    }
    let name = helper_base_name(symbol);
    let contains = |ty| find_type_component(ctx, ty, &|id| id == missing).is_some();
    let hidden = "include the missing type parameter in the type of an argument or the result of the function";
    let (message, help) = match &expr.kind {
        HirExprKind::Call { args, .. } => {
            if args.is_empty() && layout_query::is_layout_query(name) {
                return Some(layout_query::missing_target(name, expr.span, false));
            }
            let help = if contains(expr.ty) {
                "specify the missing type in a `%` annotation on the result"
            } else if args.iter().any(|arg| contains(arg.ty)) {
                "specify the missing type in a `%` annotation on the argument"
            } else {
                hidden
            };
            ("cannot infer all type arguments of this call", help)
        }
        HirExprKind::FnValue(identity) | HirExprKind::MemoizedFunctionValue(identity) => {
            if layout_query::is_layout_query(name) {
                return Some(layout_query::missing_target(name, expr.span, true));
            }
            let help = if contains(identity.function_ty) {
                "annotate the binding with the expected function type, for example `%fn i32 i32`"
            } else {
                hidden
            };
            (
                "cannot infer all type arguments of this function value",
                help,
            )
        }
        _ => return None,
    };
    Some(type_error(code, message, expr.span).with_help(help))
}

pub(super) fn type_contains_unbound_var_outside(
    ctx: &TypeCtx,
    ty: TypeId,
    allowed: &[TypeId],
) -> bool {
    find_type_component(ctx, ty, &|id| is_unbound(ctx, id, allowed)).is_some()
}

fn is_unbound(ctx: &TypeCtx, ty: TypeId, allowed: &[TypeId]) -> bool {
    matches!(ctx.get_ref(ty), TypeKind::Var(tv) if tv.binding.is_none())
        && !ctx.is_rigid_parameter(ty)
        && !allowed.iter().any(|allowed| ctx.resolve_id(*allowed) == ty)
}

/// 型を適用した箇所では、型定義側の仮引数を含めず、実際に指定した型引数をたどる。
fn find_type_component(
    ctx: &TypeCtx,
    ty: TypeId,
    matches: &impl Fn(TypeId) -> bool,
) -> Option<TypeId> {
    let ty = ctx.resolve_id(ty);
    if matches(ty) {
        return Some(ty);
    }
    let find = |&ty: &TypeId| find_type_component(ctx, ty, matches);
    match ctx.get_ref(ty) {
        TypeKind::Unit
        | TypeKind::I32
        | TypeKind::U8
        | TypeKind::F32
        | TypeKind::Bool
        | TypeKind::Char
        | TypeKind::Str
        | TypeKind::Never
        | TypeKind::Named(_)
        | TypeKind::Var(_) => None,
        TypeKind::Enum { type_params, .. } | TypeKind::Struct { type_params, .. } => {
            type_params.iter().find_map(find)
        }
        TypeKind::Function {
            type_params,
            params,
            result,
            ..
        } => type_params
            .iter()
            .chain(params)
            .find_map(find)
            .or_else(|| find(result)),
        TypeKind::Tuple { items } => items.iter().find_map(find),
        TypeKind::Apply { base, args } => {
            let base = ctx.resolve_id(*base);
            matches(base)
                .then_some(base)
                .or_else(|| args.iter().find_map(find))
        }
        TypeKind::Box(inner) | TypeKind::Reference(inner, _) => find(inner),
    }
}

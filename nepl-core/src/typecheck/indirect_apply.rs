use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;

use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{HirExpr, HirExprKind};
use crate::types::TypeKind;

use super::diagnostics::type_error;
use super::env::BindingKind;
use super::generic_call_constraints::GenericCallConstraint;
use super::type_expectation::TypeExpectation;
use super::{BlockChecker, StackEntry};

pub(super) fn apply_indirect_function_call(
    checker: &mut BlockChecker<'_>,
    func: StackEntry,
    mut args: Vec<StackEntry>,
    expected_ret: Option<TypeExpectation>,
) -> Option<StackEntry> {
    let TypeKind::Function {
        params,
        result,
        effect,
        ..
    } = checker.ctx.get(checker.ctx.resolve_id(func.ty))
    else {
        checker.diagnostics.push(type_error(
            TypeDiagnosticCode::IndirectCallRequiresFunctionValue,
            "indirect call requires a function value",
            func.expr.span,
        ));
        return None;
    };
    let unresolved = match &func.expr.kind {
        HirExprKind::FnValue(identity) | HirExprKind::MemoizedFunctionValue(identity) => {
            identity.def_id.is_none()
        }
        HirExprKind::Var(name) if checker.env.lookup_value(name).is_none() => checker
            .env
            .lookup_all_callables(name)
            .iter()
            .any(|binding| matches!(binding.kind, BindingKind::Func { def_id: None, .. })),
        _ => false,
    };
    if unresolved {
        checker.diagnostics.push(type_error(
            TypeDiagnosticCode::FunctionValueUnresolvedIdentity,
            "function value requires a resolved named function identity",
            func.expr.span,
        ));
        return None;
    }

    let name = match &func.expr.kind {
        HirExprKind::Var(name) => name.split('#').next().unwrap_or(name),
        _ => "function value",
    };
    if params.len() != args.len() {
        checker.diagnostics.push(type_error(
            TypeDiagnosticCode::ArgumentArityMismatch,
            format!(
                "`{name}` expects {} arguments, found {}",
                params.len(),
                args.len()
            ),
            func.expr.span,
        ));
        return Some(checker.failed_call_result(func.expr.span));
    }
    // The callee's signature determines the indirect call ABI. Argument types
    // can constrain its variables but cannot replace declared parameter types.
    let mut invalid = false;
    for (index, (arg, &param)) in args.iter_mut().zip(&params).enumerate() {
        if let Some(Ok(ty)) = checker.char_literal_context_type(arg, param) {
            arg.ty = ty;
            arg.expr.ty = ty;
        }
        let constraint =
            GenericCallConstraint::argument(index, param, param, arg.ty, arg.expr.span);
        if constraint.check(checker.ctx).is_err() {
            checker
                .diagnostics
                .push(constraint.error(checker.ctx, name).with_secondary_label(
                    func.expr.span,
                    Some(format!(
                        "the function type of `{name}` determines this parameter"
                    )),
                ));
            invalid = true;
        }
    }
    if invalid {
        return Some(checker.failed_call_result(func.expr.span));
    }
    if let Some(expectation) = expected_ret {
        let constraint =
            GenericCallConstraint::expected_result(result, result, expectation, func.expr.span);
        if constraint.check(checker.ctx).is_err() {
            checker
                .diagnostics
                .push(constraint.error(checker.ctx, name));
            return Some(checker.failed_call_result(func.expr.span));
        }
    }
    let resolved_params = params
        .into_iter()
        .map(|ty| checker.ctx.resolve_id(ty))
        .collect();
    let resolved_result = checker.ctx.resolve_id(result);
    Some(StackEntry {
        ty: resolved_result,
        expr: HirExpr {
            ty: resolved_result,
            kind: HirExprKind::CallIndirect {
                callee: Box::new(func.expr.clone()),
                params: resolved_params,
                result: resolved_result,
                effect,
                args: args.into_iter().map(|a| a.expr).collect(),
            },
            span: func.expr.span,
        },
        type_args: Vec::new(),
        assign: None,
        function_ref: Default::default(),
        auto_call: true,
    })
}

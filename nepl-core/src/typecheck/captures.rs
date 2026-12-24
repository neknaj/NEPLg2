//! Lambda lifting for direct calls to nested functions.
//!
//! A source signature has only the parameters supplied by the caller. Once
//! overload resolution has selected a declaration, its actual calls determine
//! which lexical values must be passed along, including through recursion.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{FuncRef, HirBody, HirExpr, HirExprKind, HirFunction, HirParam};
use crate::resolve::DefId;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::diagnostics::type_error;
use super::env::Env;

#[derive(Default)]
pub(super) struct NestedFunctions {
    functions: Vec<HirFunction>,
    scopes: BTreeMap<DefId, CaptureScope>,
}

#[derive(Default)]
struct CaptureScope {
    /// Include shadowed bindings. A call can forward one even when its
    /// original name is no longer visible at the call site.
    outer: BTreeMap<String, TypeId>,
    required: BTreeSet<String>,
    callers: BTreeSet<DefId>,
}

impl NestedFunctions {
    pub(super) fn push(&mut self, function: HirFunction, env: &Env) {
        if let Some(id) = DefId::from_span(function.span) {
            let scope = self.scopes.entry(id).or_default();
            for value in env.scopes.iter().skip(1).flat_map(|scope| &scope.values) {
                scope.outer.insert(value.hir_name().into(), value.ty);
            }
        }
        self.functions.push(function);
    }

    pub(super) fn lift(
        mut self,
        ctx: &mut TypeCtx,
        parent: &mut HirFunction,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Vec<HirFunction> {
        if self.functions.is_empty() {
            return self.functions;
        }
        let mut pending = Vec::new();
        for function in &mut self.functions {
            let Some(id) = DefId::from_span(function.span) else {
                continue;
            };
            visit(function, |expr| match &expr.kind {
                HirExprKind::Var(name) => {
                    let scope = self.scopes.get_mut(&id).unwrap();
                    if scope.outer.contains_key(name) && scope.required.insert(name.clone()) {
                        pending.push((id, name.clone()));
                    }
                }
                HirExprKind::Set { name, .. } if self.scopes[&id].outer.contains_key(name) => {
                    diagnostics.push(type_error(
                        TypeDiagnosticCode::MutationImmutable,
                        format!("cannot assign to the captured variable `{}`", source_name(name)),
                        expr.span,
                    ).with_note("a nested function receives a value, so this assignment would not update the enclosing binding")
                     .with_help("return the new value and assign it in the enclosing scope"));
                }
                HirExprKind::Call {
                    callee: FuncRef::User(_, _, Some(callee)),
                    ..
                } => {
                    if let Some(target) = self.scopes.get_mut(callee) {
                        target.callers.insert(id);
                    }
                }
                _ => {}
            });
        }
        // Propagate each (function, binding) pair once. The function that
        // declares a binding supplies it locally and ends propagation.
        while let Some((callee, name)) = pending.pop() {
            for caller in self.scopes[&callee].callers.clone() {
                let scope = self.scopes.get_mut(&caller).unwrap();
                if scope.outer.contains_key(&name) && scope.required.insert(name.clone()) {
                    pending.push((caller, name.clone()));
                }
            }
        }
        for function in self.functions.iter_mut().chain(core::iter::once(parent)) {
            if let Some(scope) = DefId::from_span(function.span).and_then(|id| self.scopes.get(&id))
            {
                add_parameters(ctx, function, scope);
            }
            visit(function, |expr| match &mut expr.kind {
                HirExprKind::Call {
                    callee: FuncRef::User(_, _, Some(id)),
                    args,
                } => {
                    if let Some(scope) = self.scopes.get(id) {
                        args.splice(
                            0..0,
                            scope.required.iter().map(|name| HirExpr {
                                ty: ctx.resolve_id(scope.outer[name]),
                                kind: HirExprKind::Var(name.clone()),
                                span: expr.span,
                            }),
                        );
                    }
                }
                HirExprKind::FnValue(identity) | HirExprKind::MemoizedFunctionValue(identity) => {
                    if let Some(scope) = identity.def_id.and_then(|id| self.scopes.get(&id)) {
                        if let Some(name) = scope.required.first() {
                            diagnostics.push(capturing_value(expr.span, source_name(name)));
                        }
                    }
                }
                _ => {}
            });
        }
        self.functions
    }
}

fn source_name(local: &str) -> &str {
    local.split_once('#').map_or(local, |(name, _)| name)
}

fn capturing_value(span: Span, name: &str) -> Diagnostic {
    type_error(
        TypeDiagnosticCode::FunctionValueCapturingUnsupported,
        format!("this function needs `{name}` from its enclosing scope"),
        span,
    )
    .with_note(
        "a function value stores only the function identity and cannot carry captured values",
    )
    .with_help("call the function directly or pass the captured value as an explicit parameter")
}

fn add_parameters(ctx: &mut TypeCtx, function: &mut HirFunction, scope: &CaptureScope) {
    if scope.required.is_empty() {
        return;
    }
    let TypeKind::Function {
        type_params,
        result,
        effect,
        ..
    } = ctx.get(function.func_ty)
    else {
        return;
    };
    function.params.splice(
        0..0,
        scope.required.iter().map(|name| HirParam {
            name: name.clone(),
            ty: ctx.resolve_id(scope.outer[name]),
            mutable: false,
        }),
    );
    let params = function.params.iter().map(|param| param.ty).collect();
    function.func_ty = ctx.function(type_params, params, result, effect);
}

fn visit(function: &mut HirFunction, mut f: impl FnMut(&mut HirExpr)) {
    let HirBody::Block(block) = &mut function.body else {
        return;
    };
    let mut pending: Vec<_> = block.lines.iter_mut().map(|line| &mut line.expr).collect();
    while let Some(expr) = pending.pop() {
        f(expr);
        match &mut expr.kind {
            HirExprKind::Call { args, .. } | HirExprKind::Intrinsic { args, .. } => {
                pending.extend(args)
            }
            HirExprKind::CallIndirect { callee, args, .. } => {
                pending.push(callee);
                pending.extend(args);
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
                pending.extend(arms.iter_mut().map(|arm| &mut arm.body));
            }
            HirExprKind::EnumConstruct { payload, .. } => pending.extend(payload.as_deref_mut()),
            HirExprKind::StructConstruct { fields, .. } => pending.extend(fields),
            HirExprKind::TupleConstruct { items } => pending.extend(items),
            HirExprKind::Block(block) => {
                pending.extend(block.lines.iter_mut().map(|line| &mut line.expr))
            }
            HirExprKind::Let { value, .. }
            | HirExprKind::Set { value, .. }
            | HirExprKind::AddrOf(value)
            | HirExprKind::Deref(value) => pending.push(value),
            HirExprKind::LiteralI32(_)
            | HirExprKind::LiteralF32(_)
            | HirExprKind::LiteralBool(_)
            | HirExprKind::LiteralStr(_)
            | HirExprKind::Unit
            | HirExprKind::Var(_)
            | HirExprKind::FnValue(_)
            | HirExprKind::MemoizedFunctionValue(_)
            | HirExprKind::Drop { .. } => {}
        }
    }
}

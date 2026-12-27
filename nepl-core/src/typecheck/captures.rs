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
use crate::hir::{FuncRef, HirExpr, HirExprKind, HirFunction, HirParam};
use crate::resolve::DefId;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::diagnostics::type_error;
use super::driver_span::span_key;
use super::env::Env;
use super::hir_visit::visit;
use super::initializers::order_initializers;

#[derive(Default)]
pub(super) struct NestedFunctions {
    forward_reads: BTreeMap<(u32, u32, u32), (Span, TypeId)>,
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
    // 宣言位置で識別し、同名の別の束縛に以前の型制約を適用しない。
    pub(super) fn record_forward_read(&mut self, declaration: Span, usage: Span, ty: TypeId) {
        self.forward_reads.entry(span_key(declaration)).or_insert((usage, ty));
    }

    pub(super) fn forward_read(&self, declaration: Span) -> Option<(Span, TypeId)> {
        self.forward_reads.get(&span_key(declaration)).copied()
    }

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
            if !self.forward_reads.is_empty() {
                order_initializers(parent, diagnostics);
            }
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
            // A call can read a local via the newly inserted capture arguments.
            order_initializers(function, diagnostics);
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

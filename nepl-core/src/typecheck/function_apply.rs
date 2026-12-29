use alloc::vec::Vec;

use crate::ast::Effect;
use crate::diagnostic_codes::{EffectDiagnosticCode, TypeDiagnosticCode};
use crate::hir::{HirExpr, HirExprKind};
use crate::span::Span;
use crate::types::{TypeId, TypeKind};

use super::control_apply::SpecialApplyResult;
use super::diagnostics::{effect_error, type_error};
use super::indirect_apply::apply_indirect_function_call;
use super::memo_call::compiler_known_primitive_for_callable;
use super::trait_call_apply::TraitMethodApplyResult;
use super::type_expectation::TypeExpectation;
use super::{BlockChecker, StackEntry};

macro_rules! function_apply_log {
    ($($arg:tt)*) => {{
        #[cfg(target_os = "none")]
        {
            let _ = core::format_args!($($arg)*);
        }
        #[cfg(not(target_os = "none"))]
        {
            std::eprintln!($($arg)*);
        }
    }};
}

impl<'a> BlockChecker<'a> {
    /// effect の違反があっても、呼び出しの型を保持して外側の式を検査する。
    /// オーバーロードの候補が複数ある場合は、選択した定義の effect を検査する。
    pub(super) fn check_call_effect(&mut self, effect: Effect, span: Span) {
        if matches!(effect, Effect::Impure) && !self.permits_impure() {
            self.diagnostics.push(effect_error(
                EffectDiagnosticCode::PureCallsImpure,
                "pure context cannot call impure function",
                span,
            ));
        }
    }

    /// Keep one stack entry for the rejected expression, so a pipe, an outer
    /// call or a let binding still consumes exactly one argument. Function
    /// checking discards this body whenever the original error is present.
    pub(super) fn failed_call_result(&mut self, span: Span) -> StackEntry {
        let ty = self.ctx.fresh_var(None);
        self.failed_call_results.push(ty);
        StackEntry {
            ty,
            expr: HirExpr {
                ty,
                kind: HirExprKind::Unit,
                span,
            },
            type_args: Vec::new(),
            assign: None,
            origin: Default::default(),
            auto_call: false,
        }
    }

    pub(super) fn apply_function(
        &mut self,
        func: StackEntry,
        params: Vec<TypeId>,
        result: TypeId,
        effect: Effect,
        mut args: Vec<StackEntry>,
        type_args: Vec<TypeId>,
        expected_ret: Option<TypeExpectation>,
    ) -> Option<StackEntry> {
        if !self.failed_call_results.is_empty() {
            if let Some(i) = args.iter().position(|arg| self.failed_call_results.contains(&arg.ty)) {
                // 一つの仮引数と結果型が同じ型変数なら、その引数の候補を
                // 外側にも伝える。残りの引数の型が一致する場合に限る。
                let result = self.ctx.resolve_id(result);
                if params.len() == args.len() && func.assign.is_none()
                    && !self.is_unresolved_overloaded_callable_entry(&func)
                    && matches!(self.ctx.get_ref(result), TypeKind::Var(_))
                    && self.ctx.resolve_id(params[i]) == result
                    && matches!(
                        args[i].origin,
                        super::model::EntryOrigin::AmbiguousResults(_)
                            | super::model::EntryOrigin::AmbiguousCharacter { .. }
                    )
                    && args.iter().enumerate().all(|(j, arg)| j == i
                        || !self.failed_call_results.contains(&arg.ty) && self.ctx.same_type(arg.ty, params[j]))
                {
                    return Some(args.swap_remove(i));
                }
                self.link_result_ambiguities(&func, &args, expected_ret.map(|e| e.target()));
                return Some(self.failed_call_result(func.expr.span));
            }
        }
        if params.is_empty() && args.len() == 1 && matches!(args[0].expr.kind, HirExprKind::Unit) {
            args.clear();
        }

        if !self.resolve_callback_arguments(&func, &mut args, expected_ret.map(|e| e.target())) {
            return Some(self.failed_call_result(func.expr.span));
        }

        if let Some(assign) = func.assign {
            self.check_call_effect(effect, func.expr.span);
            return self.apply_assignment_function(func, &params, args, assign);
        }

        match self.apply_control_special_function(&func, &args) {
            SpecialApplyResult::Handled(result) => return result,
            SpecialApplyResult::NotHandled => {}
        }

        // General call or let/set
        if let Some(name) = match &func.expr.kind {
            HirExprKind::Var(name) => Some(name.as_str()),
            HirExprKind::FnValue(identity) | HirExprKind::MemoizedFunctionValue(identity) => {
                Some(identity.symbol())
            }
            _ => None,
        } {
            if crate::log::is_verbose() {
                function_apply_log!(
                    "apply_function: callee={} type={} args=[{}] explicit_type_args=[{}]",
                    name,
                    self.ctx.type_to_string(func.ty),
                    args.iter()
                        .map(|arg| self.ctx.type_to_string(arg.ty))
                        .collect::<Vec<_>>()
                        .join(", "),
                    type_args
                        .iter()
                        .map(|ty| self.ctx.type_to_string(*ty))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            let symbol_resolved = matches!(
                &func.expr.kind,
                HirExprKind::FnValue(_) | HirExprKind::MemoizedFunctionValue(_)
            );
            let lookup;
            let bindings = if func.call_candidates().is_empty() {
                lookup = self.lookup_callable_apply_bindings(name, symbol_resolved, func.expr.span);
                if lookup.has_function_value_binding {
                    &[][..]
                } else {
                    lookup.bindings.as_slice()
                }
            } else {
                func.call_candidates()
            };
            if !bindings.is_empty() {
                if bindings.len() == 1 {
                    if let Some(primitive) = compiler_known_primitive_for_callable(
                        self.source_map,
                        name,
                        &bindings[0],
                    ) {
                        self.check_call_effect(effect, func.expr.span);
                        return self.apply_compiler_known_primitive(
                            primitive,
                            &args,
                            result,
                            func.expr.span,
                            expected_ret,
                        );
                    }
                }
                {
                    let explicit_type_args = type_args.clone();
                    let (binding, expected_ret) = match self.select_overload_candidate(
                        name,
                        bindings,
                        &args,
                        &explicit_type_args,
                        expected_ret,
                        func.expr.span,
                    ) {
                        Ok(selected) => selected,
                        Err(origin) => {
                            let mut rejected = self.failed_call_result(func.expr.span);
                            rejected.origin = origin;
                            return Some(rejected);
                        }
                    };
                    return self.apply_selected_callable_function(
                        name,
                        binding,
                        func.expr.span,
                        args,
                        type_args,
                        expected_ret,
                        result,
                    );
                }
            }
        }

        self.check_call_effect(effect, func.expr.span);
        if let HirExprKind::Var(name) = &func.expr.kind {
            if self.env.lookup_all_callables(name).is_empty() {
                match self.apply_unbound_trait_method_call(
                    name,
                    &params,
                    result,
                    &args,
                    &type_args,
                    expected_ret,
                    func.expr.span,
                ) {
                    TraitMethodApplyResult::Handled(result) => return result,
                    TraitMethodApplyResult::NotHandled => {}
                }
            } else if self.env.lookup_value(name).is_some() {
                if !matches!(self.ctx.get(func.ty), TypeKind::Function { .. }) {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::VariableNotCallable,
                        "variable is not callable",
                        func.expr.span,
                    ));
                    return None;
                }
            }
        }

        apply_indirect_function_call(self, func, args, expected_ret)
    }
}

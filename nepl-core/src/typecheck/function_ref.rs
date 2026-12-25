//! 関数値のオーバーロードを、同じ式の引数と期待型で解決する。

use alloc::boxed::Box;
use alloc::format;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{Effect, Ident};
use crate::diagnostic::type_display::type_name;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{HirExpr, HirExprKind};
use crate::types::{TypeId, TypeKind};

use super::diagnostics::type_error;
use super::env::{Binding, BindingKind};
use super::overload_candidate::OverloadCandidate;
use super::overload_narrowing::narrow_overload_candidates;
use super::signature::type_contains_unbound_var;
use super::{BlockChecker, StackEntry};

#[derive(Debug, Clone, Default)]
pub(super) enum FunctionReference {
    #[default]
    Implicit,
    Explicit,
    /// 名前解決で可視性と型引数の個数を確認した、直接呼び出しの候補を保持する。
    CallCandidates(Box<[Binding]>),
    /// 後続の引数が型を決める場合は、呼び出しの引数がそろうまで候補を保持する。
    Overloaded {
        explicit: bool,
        candidates: Box<[Binding]>,
    },
}

impl From<bool> for FunctionReference {
    fn from(explicit: bool) -> Self {
        if explicit {
            Self::Explicit
        } else {
            Self::Implicit
        }
    }
}

impl StackEntry {
    /// 代入や関数値は、同名の関数が存在しても宣言済みの型に従う。
    pub(super) fn call_candidates(&self) -> &[Binding] {
        match &self.function_ref {
            FunctionReference::CallCandidates(candidates) => candidates,
            _ => &[],
        }
    }

    pub(super) fn call_signatures(&self) -> Vec<TypeId> {
        if self.type_args.is_empty() && !self.call_candidates().is_empty() {
            self.call_candidates().iter().map(|binding| binding.ty).collect()
        } else {
            vec![self.ty]
        }
    }

    fn is_overloaded_reference(&self) -> bool {
        matches!(self.function_ref, FunctionReference::Overloaded { .. })
    }
}

impl BlockChecker<'_> {
    /// 関数型を要求する位置では、関数をそのまま渡せる場合に自動適用を抑止する。
    /// `consume select true` のように結果だけが期待型を満たす場合は select を適用する。
    pub(super) fn expects_function_value(
        &mut self,
        mut types: impl Iterator<Item = TypeId>,
        expected: Option<TypeId>,
    ) -> bool {
        let Some(target) = expected else {
            return false;
        };
        let mut producer = false;
        let value = types.any(|ty| {
            let ty = self.ctx.resolve_id(ty);
            if !matches!(self.ctx.get_ref(ty), TypeKind::Function { .. }) {
                return false;
            }
            let checkpoint = self.ctx.checkpoint();
            let (signature, _, _) = self.ctx.instantiate(ty);
            let compatible = self.ctx.unify(signature, target).is_ok();
            self.ctx.rollback(checkpoint);
            if !compatible && !producer {
                let checkpoint = self.ctx.checkpoint();
                let (signature, _, _) = self.ctx.instantiate(ty);
                if let TypeKind::Function { result, .. } = self.ctx.get(signature) {
                    producer = self.ctx.unify(result, target).is_ok();
                }
                self.ctx.rollback(checkpoint);
            }
            compatible
        });
        value || !producer
    }

    pub(super) fn validate_explicit_reference(&mut self, id: &Ident, entry: &mut StackEntry) {
        if !matches!(entry.function_ref, FunctionReference::Explicit) {
            return;
        }
        let ty = self.ctx.resolve_id(entry.ty);
        if matches!(self.ctx.get_ref(ty), TypeKind::Function { .. }) {
            return;
        }
        let actual = type_name(self.ctx, ty);
        self.diagnostics.push(
            type_error(
                TypeDiagnosticCode::FunctionRefRequiresCallable,
                format!(
                    "'@' requires a function, but `{}` has type `{actual}`",
                    id.name
                ),
                id.span,
            )
            .with_help("remove '@' to use this value, or provide a function"),
        );
        *entry = self.failed_call_result(id.span);
    }

    pub(super) fn overloaded_reference(
        &mut self,
        id: &Ident,
        candidates: Vec<Binding>,
        type_args: Vec<TypeId>,
        explicit: bool,
        expected: Option<TypeId>,
        wait_for_call: bool,
    ) -> StackEntry {
        let ty = self.ctx.fresh_var(None);
        let mut entry = StackEntry {
            ty,
            expr: HirExpr {
                ty,
                kind: HirExprKind::Var(id.name.clone()),
                span: id.span,
            },
            type_args,
            assign: None,
            function_ref: FunctionReference::Overloaded {
                explicit,
                candidates: candidates.into_boxed_slice(),
            },
            auto_call: false,
        };
        if !wait_for_call {
            let expected = expected.into_iter().collect::<Vec<_>>();
            if !self.resolve_function_reference(&mut entry, &expected, true) {
                // 後続の式では候補に共通する関数型だけを用いる。同じ引数の
                // 個数を維持すると、呼び出し側で余分な引数の誤診断を防げる。
                let FunctionReference::Overloaded { candidates, .. } = &entry.function_ref else {
                    return self.failed_call_result(id.span);
                };
                let mut common = expected.first().copied();
                if common.is_none() {
                    for binding in candidates.iter() {
                        let (ty, _, _) = self.ctx.instantiate(binding.ty);
                        common = match common {
                            Some(previous) => self.merge_expected_argument_type(previous, ty),
                            None => Some(ty),
                        };
                        if common.is_none() {
                            break;
                        }
                    }
                }
                let Some(ty) = common else {
                    return self.failed_call_result(id.span);
                };
                entry.ty = ty;
                entry.expr.ty = ty;
                entry.expr.kind = HirExprKind::Unit;
                entry.function_ref = FunctionReference::Implicit;
            }
        }
        entry
    }

    pub(super) fn resolve_callback_arguments(
        &mut self,
        func: &StackEntry,
        args: &mut [StackEntry],
        result: Option<TypeId>,
    ) -> bool {
        if !args.iter().any(StackEntry::is_overloaded_reference) {
            return true;
        }
        let signatures = func.call_signatures();
        // 一つの引数が確定すれば、別の引数と共有する型変数の制約が増える。
        // 未確定の引数が減らない段階で、残る候補を診断する。
        let mut report = false;
        loop {
            let mut progress = false;
            let mut pending = false;
            for index in 0..args.len() {
                if !args[index].is_overloaded_reference() {
                    continue;
                }
                let known = args
                    .iter()
                    .enumerate()
                    .filter(|(_, arg)| !arg.is_overloaded_reference())
                    .map(|(i, arg)| (i, arg.ty))
                    .collect::<Vec<_>>();
                let mut expected = Vec::new();
                for &signature in &signatures {
                    if let Some(ty) = self.project_argument_type(
                        &[signature],
                        index,
                        result,
                        &known,
                        Some(args.len()),
                    ) {
                        expected.push(ty);
                    }
                }
                if self.resolve_function_reference(&mut args[index], &expected, report) {
                    progress = true;
                } else if report {
                    return false;
                } else {
                    pending = true;
                }
            }
            if !pending {
                return true;
            }
            report = !progress;
        }
    }

    fn resolve_function_reference(
        &mut self,
        entry: &mut StackEntry,
        expected: &[TypeId],
        report: bool,
    ) -> bool {
        let FunctionReference::Overloaded {
            explicit,
            candidates,
        } = &entry.function_ref
        else {
            return true;
        };
        let HirExprKind::Var(name) = &entry.expr.kind else {
            return false;
        };
        let mut viable = Vec::new();
        for candidate in candidates.iter() {
            let BindingKind::Func {
                type_param_bounds,
                arity,
                ..
            } = &candidate.kind
            else {
                continue;
            };
            for &target in expected {
                // 仮の型引数と単一化の結果を他の候補に持ち越さない。
                let snapshot = self.ctx.checkpoint();
                let (ty, fresh, mapping) = self.ctx.instantiate(candidate.ty);
                let ok = (entry.type_args.is_empty() || entry.type_args.len() == fresh.len())
                    && fresh
                        .iter()
                        .zip(&entry.type_args)
                        .all(|(&var, &supplied)| self.ctx.unify(var, supplied).is_ok())
                    && self.ctx.unify(ty, target).is_ok()
                    && self
                        .check_candidate_trait_bounds(candidate.ty, ty, type_param_bounds, &mapping)
                        .is_ok();
                if ok {
                    viable.push(OverloadCandidate::from_instantiation(
                        self.ctx, candidate, ty, *arity,
                    ));
                }
                self.ctx.rollback(snapshot);
                if ok {
                    break;
                }
            }
        }
        // 関数値の取得自体に副作用はない。期待型の効果は単一化で照合済みである。
        // すべての呼び出し候補が同じ具体型を要求するときに限り、通常の
        // 呼び出しと同じ優先規則で総称関数と同名の特殊化を区別する。
        if viable.len() > 1
            && expected.first().is_some_and(|&ty| {
                !type_contains_unbound_var(self.ctx, ty)
                    && expected.iter().all(|&other| self.ctx.same_type(ty, other))
            })
        {
            viable = match narrow_overload_candidates(self.ctx, Effect::Impure, name, viable) {
                Ok(selected) => vec![selected],
                Err(reason) => reason.remaining_candidates,
            };
        }
        let mut matches = if expected.is_empty() {
            candidates.iter().collect::<Vec<_>>()
        } else {
            viable.iter().map(|item| item.binding).collect()
        };
        let span = entry.expr.span;
        if let [binding] = matches.as_slice() {
            let Some(identity) = self.function_reference(binding, &entry.type_args, span, false)
            else {
                return false;
            };
            entry.ty = identity.function_ty;
            entry.expr.ty = entry.ty;
            entry.expr.kind = HirExprKind::FnValue(identity);
            entry.function_ref = (*explicit).into();
            return true;
        }
        if !report {
            return false;
        }
        let mut error = if matches.is_empty() {
            let mut error = type_error(
                TypeDiagnosticCode::OverloadNoMatch,
                format!("no definition of `{name}` matches the required function type"),
                span,
            );
            for &target in expected.iter().take(4) {
                error = error.with_note(format!("expected `{}`", type_name(self.ctx, target)));
            }
            matches.extend(candidates.iter());
            error
        } else {
            type_error(
                TypeDiagnosticCode::OverloadAmbiguous,
                format!("more than one definition of `{name}` can be used as a function value"),
                span,
            )
            .with_help("bind the function to a variable with an explicit function type")
        };
        for candidate in matches.iter().take(4) {
            error = error.with_secondary_label(
                candidate.span,
                Some(format!(
                    "candidate `{} %{}`",
                    name,
                    type_name(self.ctx, candidate.ty)
                )),
            );
        }
        self.diagnostics.push(error);
        false
    }
}

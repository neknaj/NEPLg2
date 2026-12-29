//! 関数値のオーバーロードを、同じ式の引数と期待型で解決する。

use alloc::format;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{Effect, Ident};
use crate::diagnostic::type_display::type_name;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{HirExpr, HirExprKind};
use crate::types::{TypeId, TypeKind};

use super::call_expectations::CallSignature;
use super::diagnostics::type_error;
use super::env::{Binding, BindingKind};
use super::model::EntryOrigin;
use super::overload_candidate::{OverloadCandidate, OverloadCandidateStats, MAX_CANDIDATES};
use super::overload_diagnostic::{
    label_candidate, note_omitted_candidates, trait_bound_error, type_argument_count_error,
};
use super::overload_narrowing::narrow_overload_candidates;
use super::signature::type_contains_unbound_var;
use super::{BlockChecker, StackEntry};

impl StackEntry {
    /// 代入や関数値は、同名の関数が存在しても宣言済みの型に従う。
    pub(super) fn call_candidates(&self) -> &[Binding] {
        match &self.origin {
            EntryOrigin::CallCandidates(candidates) => candidates,
            _ => &[],
        }
    }

    pub(super) fn call_signatures(&self) -> Vec<CallSignature<'_>> {
        if self.call_candidates().is_empty() {
            vec![CallSignature::Value(self.ty)]
        } else {
            self.call_candidates()
                .iter()
                .map(|binding| CallSignature::Declared(binding, &self.type_args))
                .collect()
        }
    }

    fn is_overloaded_reference(&self) -> bool {
        matches!(self.origin, EntryOrigin::Overloaded { .. })
    }
}

impl BlockChecker<'_> {
    /// 関数型を要求する位置では、関数をそのまま渡せる場合に自動適用を抑止する。
    /// `consume select true` のように結果だけが期待型を満たす場合は select を適用する。
    pub(super) fn expects_function_value(
        &mut self,
        mut types: impl Iterator<Item = TypeId>,
        expected: &[TypeId],
    ) -> bool {
        if expected.is_empty() {
            return false;
        }
        let mut producer = false;
        let value = types.any(|ty| {
            let ty = self.ctx.resolve_id(ty);
            if !matches!(self.ctx.get_ref(ty), TypeKind::Function { .. }) {
                return false;
            }
            expected.iter().any(|&target| {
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
            })
        });
        value || !producer
    }

    pub(super) fn validate_explicit_reference(&mut self, id: &Ident, entry: &mut StackEntry) {
        if !matches!(entry.origin, EntryOrigin::Explicit) {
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

    /// 名前の解決後は、参照の具体化に失敗しても式の位置に値を一つ残す。
    /// これにより外側の引数や `let` の右辺が欠落したと誤診断するのを防ぐ。
    pub(super) fn selected_symbol_entry(
        &mut self,
        binding: &Binding,
        id: &Ident,
        type_args: Vec<TypeId>,
        explicit: bool,
        auto_call: bool,
        qualified: bool,
    ) -> StackEntry {
        let mut origin = explicit.into();
        let (ty, kind) = if binding.kind.is_callable() && !auto_call {
            let Some(identity) = self.function_reference(binding, &type_args, id.span) else {
                return self.failed_call_result(id.span);
            };
            (identity.function_ty, HirExprKind::FnValue(identity))
        } else {
            // 修飾名と別名は、既に可視性を検査した候補を直接適用する。
            // 公開シグネチャから復元した宣言も、関数値の定義 ID なしで呼び出せる。
            // 単独の総称関数でも、仮引数の型だけから trait 制約を復元できない。
            let bounded = matches!(&binding.kind, BindingKind::Func { type_param_bounds, .. }
                if !type_param_bounds.is_empty());
            if binding.kind.is_callable() && (qualified || binding.name != id.name || bounded) {
                origin = EntryOrigin::CallCandidates(vec![binding.clone()].into_boxed_slice());
            }
            (binding.ty, HirExprKind::Var(binding.hir_name().into()))
        };
        StackEntry {
            ty,
            expr: HirExpr { ty, kind, span: id.span },
            type_args,
            assign: None,
            origin,
            auto_call,
        }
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
        if !type_args.is_empty()
            && candidates.iter().all(|binding| {
                !matches!(self.ctx.get_ref(self.ctx.resolve_id(binding.ty)),
                    TypeKind::Function { type_params, .. } if type_params.len() == type_args.len())
            })
        {
            self.diagnostics.push(type_argument_count_error(
                self.ctx, &id.name, id.span, &candidates, type_args.len(),
            ));
            return self.failed_call_result(id.span);
        }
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
            origin: EntryOrigin::Overloaded {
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
                let EntryOrigin::Overloaded { candidates, .. } = &entry.origin else {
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
                entry.origin = EntryOrigin::Implicit;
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
                // 未選択の関数にも式の型注釈が適用されている場合がある。
                // 各候補の仮引数と照合し、両方を満たす関数型を求める。
                let known = args
                    .iter()
                    .enumerate()
                    .filter(|(_, arg)| {
                        !arg.is_overloaded_reference()
                            || !matches!(self.ctx.get_ref(self.ctx.resolve_id(arg.ty)), TypeKind::Var(_))
                    })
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
                // 外側の候補が尽きても、注釈だけで参照が確定すれば
                // 不一致は関数値を受け取る呼び出しで診断できる。
                if expected.is_empty() {
                    if let Some(&(_, ty)) = known.iter().find(|&&(i, _)| i == index) {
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
        let EntryOrigin::Overloaded {
            explicit,
            candidates,
        } = &entry.origin
        else {
            return true;
        };
        let HirExprKind::Var(name) = &entry.expr.kind else {
            return false;
        };
        let mut viable = Vec::new();
        let mut stats = OverloadCandidateStats::default();
        let unconstrained = expected.is_empty() && entry.type_args.is_empty();
        let common_target = expected
            .first()
            .copied()
            .filter(|&ty| expected.iter().all(|&other| self.ctx.same_type(ty, other)));
        for candidate in candidates.iter() {
            stats.record_considered();
            let BindingKind::Func {
                type_param_bounds,
                arity,
                ..
            } = &candidate.kind
            else {
                continue;
            };
            // 期待型のない `@f<T>` でも、指定された型引数だけで制約を検査できる。
            let targets = expected
                .iter()
                .copied()
                .map(Some)
                .chain((expected.is_empty() && !unconstrained).then_some(None));
            for target in targets {
                // 仮の型引数と単一化の結果を他の候補に持ち越さない。
                let snapshot = self.ctx.checkpoint();
                let (ty, fresh, mapping) = self.ctx.instantiate(candidate.ty);
                let mut ok = (entry.type_args.is_empty() || entry.type_args.len() == fresh.len())
                    && fresh
                        .iter()
                        .zip(&entry.type_args)
                        .all(|(&var, &supplied)| self.ctx.unify(var, supplied).is_ok())
                    && target.is_none_or(|ty_expected| self.ctx.unify(ty, ty_expected).is_ok());
                if ok {
                    if let Err(reason) = self.check_candidate_trait_bounds(
                        candidate.ty,
                        ty,
                        type_param_bounds,
                        &mapping,
                    ) {
                        // 複数の期待型を別々に試したときの失敗を、単一の型の制約として示さない。
                        if report && (target.is_none() || common_target.is_some()) {
                            stats.record_trait_rejection(self.ctx, reason);
                        }
                        ok = false;
                    }
                }
                if ok {
                    stats.record_accepted();
                    viable.push(OverloadCandidate::from_instantiation(
                        self.ctx, candidate, ty, *arity,
                    ));
                }
                self.ctx.rollback(snapshot);
                if ok || common_target.is_some() {
                    break;
                }
            }
        }
        // 関数値の取得自体に副作用はない。期待型の effect は単一化で照合済みである。
        // すべての呼び出し候補が同じ具体型を要求するときに限り、通常の
        // 呼び出しと同じ優先規則で総称関数と同名の特殊化を区別する。
        if viable.len() > 1
            && common_target.is_some_and(|ty| !type_contains_unbound_var(self.ctx, ty))
        {
            viable = match narrow_overload_candidates(self.ctx, Effect::Impure, name, viable) {
                Ok(selected) => vec![selected],
                Err(reason) => reason.remaining_candidates,
            };
        }
        let mut matches = if unconstrained {
            candidates.iter().collect::<Vec<_>>()
        } else {
            viable.iter().map(|item| item.binding).collect()
        };
        let span = entry.expr.span;
        if let [binding] = matches.as_slice() {
            let Some(identity) = self.function_reference(binding, &entry.type_args, span)
            else {
                return false;
            };
            if self.ctx.unify(entry.ty, identity.function_ty).is_err() {
                self.diagnostics.push(type_error(
                    TypeDiagnosticCode::AnnotationMismatch,
                    format!(
                        "expected `{}`, but `{name}` has type `{}`",
                        type_name(self.ctx, entry.ty),
                        type_name(self.ctx, identity.function_ty),
                    ),
                    span,
                ));
                return false;
            }
            entry.ty = identity.function_ty;
            entry.expr.ty = entry.ty;
            entry.expr.kind = HirExprKind::FnValue(identity);
            entry.origin = (*explicit).into();
            return true;
        }
        if !report {
            return false;
        }
        let mut error = if matches.is_empty() {
            if let Some(mut error) = trait_bound_error(self.ctx, name, span, candidates, &stats) {
                if let Some(target) = common_target {
                    error = error.with_note(format!("expected `{}`", type_name(self.ctx, target)));
                }
                self.diagnostics.push(error);
                return false;
            }
            let mut error = type_error(
                TypeDiagnosticCode::OverloadNoMatch,
                format!("no definition of `{name}` matches the required function type"),
                span,
            );
            for &target in expected.iter().take(MAX_CANDIDATES) {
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
        for candidate in matches.iter().take(MAX_CANDIDATES) {
            error = label_candidate(self.ctx, name, span, error, candidate);
        }
        let error = note_omitted_candidates(error, matches.len());
        self.diagnostics.push(error);
        false
    }
}

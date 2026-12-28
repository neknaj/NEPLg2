//! Explain overload resolution using the call site and visible declarations.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::diagnostic::type_display::type_name;
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::diagnostics::type_error;
use super::env::{Binding, BindingKind};
use super::model::EntryOrigin;
use super::overload_candidate::{OverloadAmbiguityReason, OverloadCandidateStats, MAX_CANDIDATES};
use super::signature::type_contains_unbound_var;
use super::type_expectation::TypeExpectation;
use super::StackEntry;

mod argument;
mod linked;

pub(super) struct CallSite<'a> {
    pub(super) ctx: &'a TypeCtx,
    pub(super) name: &'a str,
    pub(super) span: Span,
    pub(super) args: &'a [StackEntry],
    pub(super) expected: Option<TypeExpectation>,
}

impl CallSite<'_> {
    /// 候補の仮具体化は既に取り消しているため、宣言中の確定した型だけを保持する。
    fn concrete_result(&self, binding: &Binding) -> Option<TypeId> {
        let TypeKind::Function { result, .. } = self.ctx.get_ref(self.ctx.resolve_id(binding.ty))
        else {
            return None;
        };
        self.concrete_type(*result)
    }

    fn concrete_type(&self, ty: TypeId) -> Option<TypeId> {
        let ty = self.ctx.resolve_id(ty);
        (!type_contains_unbound_var(self.ctx, ty)
            && !matches!(self.ctx.get_ref(ty), TypeKind::Never))
        .then_some(ty)
    }

    /// 結果か一つの引数に型を指定すれば、すべての候補を個別に選べる場合に限る。
    /// 候補や型名が省略された場合は、不完全な選択肢を提示しない。
    fn annotation_choices(
        &self,
        ambiguity: &OverloadAmbiguityReason<'_>,
        parameter: Option<usize>,
    ) -> Option<String> {
        let candidates = &ambiguity.remaining_candidates;
        if !(2..=MAX_CANDIDATES).contains(&candidates.len()) {
            return None;
        }
        let mut choices = Vec::new();
        for candidate in candidates {
            let binding = candidate.binding;
            let ty = if let Some(index) = parameter {
                let TypeKind::Function { params, .. } =
                    self.ctx.get_ref(self.ctx.resolve_id(binding.ty))
                else {
                    return None;
                };
                self.concrete_type(*params.get(index)?)?
            } else {
                self.concrete_result(binding)?
            };
            let name = type_name(self.ctx, ty);
            if name.contains('…') || name.contains('(') || name.contains(')') {
                return None;
            }
            let annotation = format!("`%{name}`");
            if choices.contains(&annotation) {
                return None;
            }
            choices.push(annotation);
        }
        Some(choices.join(" or "))
    }

    pub(super) fn ambiguous(&self, ambiguity: &OverloadAmbiguityReason<'_>) -> Diagnostic {
        let candidates = &ambiguity.remaining_candidates;
        let diagnostic = type_error(
            TypeDiagnosticCode::OverloadAmbiguous,
            format!(
                "{} definitions of `{}` match this call",
                candidates.len(),
                self.name
            ),
            self.span,
        );
        let mut diagnostic = self.describe_call(diagnostic);
        for candidate in candidates.iter().take(MAX_CANDIDATES) {
            diagnostic = self.label_candidate(diagnostic, candidate.binding);
        }
        diagnostic = note_omitted_candidates(diagnostic, candidates.len());
        if let Some(annotations) = self.annotation_choices(ambiguity, None) {
            return diagnostic.with_help(format!(
                "annotate the result of `{}` with {annotations}",
                self.name,
            ));
        }
        for (index, arg) in self.args.iter().enumerate() {
            if !matches!(arg.origin, EntryOrigin::CharLiteral)
                && !type_contains_unbound_var(self.ctx, arg.ty)
            {
                continue;
            }
            let Some(annotations) = self.annotation_choices(ambiguity, Some(index)) else {
                continue;
            };
            if !arg.expr.span.is_empty() && arg.expr.span != self.span {
                diagnostic = diagnostic.with_secondary_label(
                    arg.expr.span,
                    Some(String::from("the definitions require different types for this argument")),
                );
            }
            return diagnostic.with_help(format!(
                "annotate argument {} of `{}` with {annotations}",
                index + 1,
                self.name,
            ));
        }
        diagnostic.with_help("give the ambiguous argument a type annotation or qualify the function name with its module")
    }

    pub(super) fn no_match(
        &self,
        bindings: &[Binding],
        explicit_type_args: &[TypeId],
        stats: &OverloadCandidateStats,
        generic_conflict: Option<Diagnostic>,
    ) -> Diagnostic {
        let error = if stats.rejected_only_by_type_argument_count() {
            return type_argument_count_error(
                self.ctx,
                self.name,
                self.span,
                bindings,
                explicit_type_args.len(),
            );
        } else if let Some(error) =
            trait_bound_error(self.ctx, self.name, self.span, bindings, stats)
        {
            return self.describe_call(error);
        } else if let Some(conflict) = generic_conflict {
            conflict
        } else if let Some(rejections) = stats.closest_argument_rejections() {
            return self.argument_error(bindings, rejections);
        } else if let Some(expected) = self.expected.filter(|_| stats.rejected_only_by_result()) {
            self.result_error(bindings, expected)
        } else {
            type_error(
                TypeDiagnosticCode::OverloadNoMatch,
                format!("no definition of `{}` matches this call", self.name),
                self.span,
            )
        };
        let mut diagnostic = self.describe_call(error);
        for binding in bindings.iter().take(MAX_CANDIDATES) {
            diagnostic = self.label_candidate(diagnostic, binding);
        }
        note_omitted_candidates(diagnostic, bindings.len())
    }

    fn result_error(&self, bindings: &[Binding], expected: TypeExpectation) -> Diagnostic {
        let required = type_name(self.ctx, expected.target());
        let error = type_error(
            TypeDiagnosticCode::OverloadNoMatch,
            format!("no matching definition of `{}` returns `{required}` here", self.name),
            self.span,
        );
        // 結果型の判定は引数の照合より先に行う。引数に合う宣言が確定する前に
        // 特定の候補を勧めたり、型変数を具体型として示したりしない。
        let common = || {
            let mut result = None;
            for binding in bindings {
                let TypeKind::Function { result: ty, .. } =
                    self.ctx.get_ref(self.ctx.resolve_id(binding.ty))
                else {
                    return None;
                };
                let ty = self.ctx.resolve_id(*ty);
                if result.is_some_and(|previous| previous != ty)
                    || type_contains_unbound_var(self.ctx, ty)
                    || matches!(self.ctx.get_ref(ty), TypeKind::Never)
                {
                    return None;
                }
                result = Some(ty);
            }
            let name = type_name(self.ctx, result?);
            (name != required && !name.contains('…')).then_some(name)
        };
        if let Some(result) = common().filter(|_| expected.diagnostic_span(self.span) != self.span) {
            error.with_help(format!(
                "use `%{result}` for the result or explicitly convert the result to `{required}`",
            ))
        } else {
            error.with_help(format!(
                "check the result type of the definition that accepts these arguments, or convert its result to `{required}`",
            ))
        }
    }

    fn describe_call(&self, mut diagnostic: Diagnostic) -> Diagnostic {
        let args = self
            .args
            .iter()
            .map(|arg| type_name(self.ctx, arg.ty))
            .collect::<Vec<_>>();
        diagnostic = diagnostic.with_note(match args.len() {
            0 => String::from("this call has no arguments"),
            1 => format!("the argument has type `{}`", args[0]),
            _ => format!("the argument types are `{}`", args.join("`, `")),
        });
        if let Some(expected) = self.expected {
            let ty = type_name(self.ctx, expected.target());
            if ty != "." {
                let span = expected.diagnostic_span(self.span);
                let message = format!("this call must return `{ty}`");
                diagnostic = if span.is_empty() || span == self.span {
                    diagnostic.with_note(message)
                } else {
                    diagnostic.with_secondary_label(span, Some(message))
                };
            }
        }
        diagnostic
    }

    fn label_candidate(&self, diagnostic: Diagnostic, binding: &Binding) -> Diagnostic {
        label_candidate(self.ctx, self.name, self.span, diagnostic, binding)
    }
}

pub(super) fn label_candidate(
    ctx: &TypeCtx,
    name: &str,
    span: Span,
    mut diagnostic: Diagnostic,
    binding: &Binding,
) -> Diagnostic {
    let BindingKind::Func {
        type_param_bounds, ..
    } = &binding.kind
    else {
        return diagnostic;
    };
    let mut label = format!("candidate `{} %{}`", name, type_name(ctx, binding.ty));
    let mut bounds = Vec::new();
    for (param, traits) in type_param_bounds.iter() {
        for bound in traits {
            bounds.push(format!(
                "{}: {}",
                type_name(ctx, param.type_id()),
                bound.display_name(ctx)
            ));
        }
    }
    if !bounds.is_empty() {
        label.push_str(&format!(" requires `{}`", bounds.join("`, `")));
    }
    if binding.span.is_empty() || binding.span == span {
        diagnostic = diagnostic.with_note(label);
    } else {
        diagnostic = diagnostic.with_secondary_label(binding.span, Some(label));
    }
    diagnostic
}

pub(super) fn type_argument_count_error(
    ctx: &TypeCtx,
    name: &str,
    span: Span,
    bindings: &[Binding],
    supplied: usize,
) -> Diagnostic {
    let mut counts = Vec::new();
    for binding in bindings {
        if let TypeKind::Function { type_params, .. } = ctx.get_ref(ctx.resolve_id(binding.ty)) {
            counts.push(type_params.len());
        }
    }
    counts.sort_unstable();
    counts.dedup();
    let expected = counts
        .iter()
        .map(|n| format!("{n}"))
        .collect::<Vec<_>>()
        .join(" or ");
    let mut error = type_error(
        TypeDiagnosticCode::OverloadTypeArgsMismatch,
        format!(
            "wrong number of type arguments for `{name}`: expected {expected}, found {supplied}"
        ),
        span,
    );
    for binding in bindings.iter().take(MAX_CANDIDATES) {
        if let TypeKind::Function { type_params, .. } = ctx.get_ref(ctx.resolve_id(binding.ty)) {
            let message = match type_params.len() {
                0 => "this definition has no type parameters".into(),
                1 => "this definition has one type parameter".into(),
                n => format!("this definition has {n} type parameters"),
            };
            if !binding.span.is_empty() && binding.span != span {
                error = error.with_secondary_label(binding.span, Some(message));
            }
        }
    }
    note_omitted_candidates(error, bindings.len()).with_help(if counts == [0] {
        "remove the type arguments after the function name"
    } else {
        "match the type parameters of one definition or omit the type arguments for inference"
    })
}

/// 呼び出しと関数値で、型が一致した定義の制約を同じ形式で示す。
pub(super) fn trait_bound_error(
    ctx: &TypeCtx,
    name: &str,
    span: Span,
    bindings: &[Binding],
    stats: &OverloadCandidateStats,
) -> Option<Diagnostic> {
    if stats.needs_type_for_trait_bound() {
        return Some(
            type_error(
                TypeDiagnosticCode::GenericTypeArgsUnresolved,
                format!("cannot infer which type to check against the trait bounds of `{name}`"),
                span,
            )
            .with_help(
                "specify the missing type in the result annotation or in the type arguments",
            ),
        );
    }
    if stats.failed_bounds.is_empty() {
        return None;
    }
    let message = if stats.trait_bound_unsatisfied == 1 {
        let failure = &stats.failed_bounds[0];
        format!(
            "`{}` does not implement `{}` required by `{}`",
            failure.target, failure.required, name
        )
    } else {
        format!(
            "no matching definition of `{}` has all its trait bounds satisfied",
            name
        )
    };
    let mut diagnostic = type_error(TypeDiagnosticCode::TraitBoundUnsatisfied, message, span);
    for failure in &stats.failed_bounds {
        let binding = &bindings[failure.declaration];
        let mut label = format!("candidate `{} %{}`", name, type_name(ctx, binding.ty));
        if stats.trait_bound_unsatisfied > 1 {
            label.push_str(&format!(
                " requires `{}` to implement `{}`",
                failure.target, failure.required
            ));
        }
        if binding.span.is_empty() || binding.span == span {
            diagnostic = diagnostic.with_note(label);
        } else {
            diagnostic = diagnostic.with_secondary_label(binding.span, Some(label));
        }
    }
    Some(
        note_omitted_candidates(diagnostic, stats.trait_bound_unsatisfied)
            .with_help("choose a type that satisfies all the bounds of one definition"),
    )
}

pub(super) fn note_omitted_candidates(diagnostic: Diagnostic, count: usize) -> Diagnostic {
    if count > MAX_CANDIDATES {
        diagnostic.with_note(format!("showing {MAX_CANDIDATES} of {count} definitions"))
    } else {
        diagnostic
    }
}

//! Explain overload resolution using the call site and visible declarations.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::ast::Effect;
use crate::diagnostic::type_display::type_name;
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::diagnostics::type_error;
use super::env::{Binding, BindingKind};
use super::overload_candidate::{OverloadAmbiguityReason, OverloadCandidateStats};
use super::type_expectation::TypeExpectation;
use super::StackEntry;

const MAX_CANDIDATES: usize = 4;

pub(super) struct CallSite<'a> {
    pub(super) ctx: &'a TypeCtx,
    pub(super) name: &'a str,
    pub(super) span: Span,
    pub(super) args: &'a [StackEntry],
    pub(super) expected: Option<TypeExpectation>,
}

impl CallSite<'_> {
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
        let mut results = Vec::new();
        for candidate in candidates.iter().take(MAX_CANDIDATES) {
            diagnostic = self.label_candidate(diagnostic, candidate.binding);
            if let TypeKind::Function { result, .. } = self.ctx.get(candidate.binding.ty) {
                if matches!(
                    self.ctx.get(self.ctx.resolve_id(result)),
                    TypeKind::Unit
                        | TypeKind::I32
                        | TypeKind::U8
                        | TypeKind::F32
                        | TypeKind::Char
                        | TypeKind::Str
                        | TypeKind::Bool
                ) {
                    let name = type_name(self.ctx, result);
                    if !results.contains(&name) {
                        results.push(name);
                    }
                }
            }
        }
        diagnostic = note_omitted_candidates(diagnostic, candidates.len());
        if results.len() == candidates.len() {
            let annotations = results
                .iter()
                .map(|ty| format!("`%{ty}`"))
                .collect::<Vec<_>>()
                .join(" or ");
            diagnostic.with_help(format!(
                "bind the result of `{}` to a separate `let` and put {annotations} after the variable name to choose the result type",
                self.name,
            ))
        } else {
            diagnostic.with_help("give the ambiguous argument a type annotation or qualify the function name with its module")
        }
    }

    pub(super) fn no_match(
        &self,
        bindings: &[Binding],
        explicit_type_args: &[TypeId],
        stats: &OverloadCandidateStats,
        generic_conflict: Option<Diagnostic>,
    ) -> Diagnostic {
        let error = if let Some(conflict) = generic_conflict {
            conflict
        } else if stats.rejected_only_by_type_argument_count() {
            type_error(
                TypeDiagnosticCode::OverloadTypeArgsMismatch,
                format!(
                    "no definition of `{}` takes this many type arguments ({})",
                    self.name,
                    explicit_type_args.len()
                ),
                self.span,
            )
            .with_help("check the number of type parameters declared after the function name")
        } else if stats.needs_type_for_trait_bound() {
            type_error(
                TypeDiagnosticCode::GenericTypeArgsUnresolved,
                format!(
                    "cannot infer which type to check against the trait bounds of `{}`",
                    self.name
                ),
                self.span,
            )
            .with_help(
                "specify the missing type in the result annotation or in the call's type arguments",
            )
        } else if stats.rejected_only_by_trait_bounds_after_materialization() {
            type_error(
                TypeDiagnosticCode::TraitBoundUnsatisfied,
                format!(
                    "the arguments to `{}` do not satisfy the required trait bounds",
                    self.name
                ),
                self.span,
            )
            .with_help("use an argument type that implements the traits required by one definition")
        } else if let Some(mismatch) = self.callback_effect_mismatch(bindings, explicit_type_args) {
            mismatch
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

    /// 引数の個数と明示した型引数の個数が合う全候補が、同じ位置で
    /// 同じ effect を要求するときに限り、引数の effect が異なることを報告する。
    fn callback_effect_mismatch(
        &self,
        bindings: &[Binding],
        explicit: &[TypeId],
    ) -> Option<Diagnostic> {
        let candidates = bindings
            .iter()
            .filter_map(|binding| {
                let TypeKind::Function {
                    type_params,
                    params,
                    ..
                } = self.ctx.get_ref(self.ctx.resolve_id(binding.ty))
                else {
                    return None;
                };
                (params.len() == self.args.len()
                    && (explicit.is_empty() || type_params.len() == explicit.len()))
                .then_some(params)
            })
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            return None;
        }
        for (index, arg) in self.args.iter().enumerate() {
            let TypeKind::Function { effect, .. } = self.ctx.get_ref(self.ctx.resolve_id(arg.ty))
            else {
                continue;
            };
            if !candidates.iter().all(|params| {
                matches!(
                    self.ctx.get_ref(self.ctx.resolve_id(params[index])),
                    TypeKind::Function { effect: required, .. } if required != effect
                )
            }) {
                continue;
            }
            let (required, help) = match effect {
                Effect::Impure => (
                    "a pure function",
                    "pass a pure function here and perform any I/O separately",
                ),
                Effect::Pure => (
                    "an impure function",
                    "this parameter requires a function declared with '%impure fn'",
                ),
            };
            let actual = type_name(self.ctx, arg.ty);
            return Some(
                type_error(
                    TypeDiagnosticCode::OverloadNoMatch,
                    format!(
                        "argument {} of `{}` requires {required}, found `{actual}`",
                        index + 1,
                        self.name
                    ),
                    arg.expr.span,
                )
                .with_help(help),
            );
        }
        None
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

    fn label_candidate(&self, mut diagnostic: Diagnostic, binding: &Binding) -> Diagnostic {
        let BindingKind::Func {
            type_param_bounds, ..
        } = &binding.kind
        else {
            return diagnostic;
        };
        let mut label = format!(
            "candidate `{} %{}`",
            self.name,
            type_name(self.ctx, binding.ty)
        );
        let mut bounds = Vec::new();
        for (param, traits) in type_param_bounds.iter() {
            for bound in traits {
                bounds.push(format!(
                    "{}: {}",
                    type_name(self.ctx, param.type_id()),
                    bound.display_name(self.ctx)
                ));
            }
        }
        if !bounds.is_empty() {
            label.push_str(&format!(" requires `{}`", bounds.join("`, `")));
        }
        if binding.span.is_empty() || binding.span == self.span {
            diagnostic = diagnostic.with_note(label);
        } else {
            diagnostic = diagnostic.with_secondary_label(binding.span, Some(label));
        }
        diagnostic
    }
}

fn note_omitted_candidates(diagnostic: Diagnostic, count: usize) -> Diagnostic {
    if count > MAX_CANDIDATES {
        diagnostic.with_note(format!("showing {MAX_CANDIDATES} of {count} definitions"))
    } else {
        diagnostic
    }
}

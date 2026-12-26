//! 一致した引数と期待される結果型に基づいて、不一致の位置を示す。

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::ast::Effect;
use crate::diagnostic::type_display::type_name;
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::HirExprKind;
use crate::types::{TypeId, TypeKind};

use super::super::diagnostics::type_error;
use super::super::env::Binding;
use super::super::overload_candidate::ArgumentRejections;
use super::super::signature::type_contains_unbound_var;
use super::{note_omitted_candidates, CallSite};

impl CallSite<'_> {
    pub(super) fn argument_error(
        &self,
        bindings: &[Binding],
        rejections: &ArgumentRejections,
    ) -> Diagnostic {
        let candidates = rejections.declarations(bindings);
        let params = candidates
            .iter()
            .filter_map(|binding| {
                let TypeKind::Function { params, .. } =
                    self.ctx.get_ref(self.ctx.resolve_id(binding.ty))
                else {
                    return None;
                };
                Some(params.as_slice())
            })
            .collect::<Vec<_>>();
        let diagnostic = self.explain_argument(rejections, &params);
        let mut diagnostic = self.describe_call(diagnostic);
        for binding in candidates {
            diagnostic = self.label_candidate(diagnostic, binding);
        }
        note_omitted_candidates(diagnostic, rejections.count)
    }

    fn explain_argument(
        &self,
        rejected: &ArgumentRejections,
        signatures: &[&[TypeId]],
    ) -> Diagnostic {
        let index = rejected.index;
        let arg = &self.args[index];
        let subject = format!("argument {} of `{}`", index + 1, self.name);
        let actual = type_name(self.ctx, arg.ty);
        let error = |message: String| {
            type_error(TypeDiagnosticCode::OverloadNoMatch, message, arg.expr.span)
        };
        if rejected.out_of_range {
            if let HirExprKind::LiteralI32(value) = arg.expr.kind {
                return error(format!(
                    "the character U+{value:04X} in {subject} is outside the range of `u8`"
                ))
                .with_help("use a character from U+0000 to U+00FF or choose a parameter of type `char` or `i32`");
            }
        }
        // 表示上限で候補を省略した場合、表示した型だけを受理するとは限らない。
        if signatures.len() == rejected.count {
            let params = signatures
                .iter()
                .map(|args| args[index])
                .collect::<Vec<_>>();
            if let TypeKind::Function { effect, .. } = self.ctx.get_ref(self.ctx.resolve_id(arg.ty))
            {
                if params.iter().all(|&ty| {
                    matches!(
                        self.ctx.get_ref(self.ctx.resolve_id(ty)),
                        TypeKind::Function { effect: required, .. } if required != effect
                    )
                }) {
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
                    return error(format!("{subject} requires {required}, found `{actual}`"))
                        .with_help(help);
                }
            }
            if !type_contains_unbound_var(self.ctx, arg.ty)
                && params
                    .iter()
                    .all(|&ty| !type_contains_unbound_var(self.ctx, ty))
            {
                let mut expected = params
                    .iter()
                    .map(|&ty| type_name(self.ctx, ty))
                    .collect::<Vec<_>>();
                expected.sort_unstable();
                expected.dedup();
                // 型名の省略や同名の型により、異なる型の表示が一致する場合がある。
                if !expected.contains(&actual) {
                    let names = expected.join("` or `");
                    let mut diagnostic =
                        error(format!("{subject} has type `{actual}`, expected `{names}`"));
                    if expected.len() == 1 {
                        let ty = self.ctx.resolve_id(params[0]);
                        if self.args.len() == 2
                            && self.ctx.resolve_id(self.args[1 - index].ty) == ty
                            && signatures
                                .iter()
                                .all(|params| params.iter().all(|&p| self.ctx.resolve_id(p) == ty))
                        {
                            let other = &self.args[1 - index];
                            return diagnostic.with_secondary_label(
                                other.expr.span, Some(format!("argument {} has type `{names}`", 2 - index))
                            ).with_help(format!(
                                "use `{names}` for both arguments to call this definition of `{}`", self.name
                            ));
                        }
                        diagnostic = diagnostic.with_help(format!(
                            "pass a value of type `{names}` as argument {}",
                            index + 1
                        ));
                    } else {
                        diagnostic = diagnostic.with_help(format!(
                            "use one of these types for argument {} to select a definition of `{}`",
                            index + 1,
                            self.name
                        ));
                    }
                    return diagnostic;
                }
            }
        }
        error(format!("{subject} does not match the parameter type")).with_help(
            "compare the argument with the corresponding parameter in the candidate signatures",
        )
    }
}

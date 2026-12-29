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

use super::super::ascription::char_byte_range_error;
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
        let diagnostic = self.explain_argument(rejections, &params, bindings.len() > 1);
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
        overloaded: bool,
    ) -> Diagnostic {
        let index = rejected.index;
        let arg = &self.args[index];
        let subject = format!("argument {} of `{}`", index + 1, self.name);
        let actual = type_name(self.ctx, arg.ty);
        let error = |message: String| {
            type_error(TypeDiagnosticCode::OverloadNoMatch, message, arg.expr.span)
        };
        if rejected.out_of_range && arg.integer_value().is_none() {
            if let HirExprKind::LiteralI32(value) = arg.expr.kind {
                // 選択肢が一つなら、前置式とパイプのどちらでも同じ範囲違反を示す。
                let code = if overloaded {
                    TypeDiagnosticCode::OverloadNoMatch
                } else {
                    TypeDiagnosticCode::LiteralCharOutOfRange
                };
                return char_byte_range_error(
                    code,
                    arg.expr.span,
                    value,
                    Some(&subject),
                );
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
                if expected.len() == 1 && expected[0] == actual {
                    if let Some(diagnostic) = self.callback_arity_error(&subject, index, &params) {
                        return diagnostic;
                    }
                }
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

    // 同一の前置型表記でも、呼び出しが受け取る引数の個数と返す型は異なり得る。
    // 全候補がこの区別で一致するときに限り、必要な呼び出し方を提示する。
    fn callback_arity_error(
        &self,
        subject: &str,
        index: usize,
        params: &[TypeId],
    ) -> Option<Diagnostic> {
        let shape = |ty| match self.ctx.get_ref(self.ctx.resolve_id(ty)) {
            TypeKind::Function { params, result, .. } => Some((params.len(), *result)),
            _ => None,
        };
        let arg = &self.args[index];
        let (given, actual_result) = shape(arg.ty)?;
        let required = shape(*params.first()?)?;
        if required.0 == given || params.iter().any(|&ty| shape(ty) != Some(required)) {
            return None;
        }
        let describe = |count, result| {
            let noun = if count == 1 { "argument" } else { "arguments" };
            let result = type_name(self.ctx, result);
            format!("takes {count} {noun} and returns `{result}`")
        };
        let need = describe(required.0, required.1);
        let found = describe(given, actual_result);
        Some(
            type_error(
                TypeDiagnosticCode::OverloadNoMatch,
                format!("{subject} requires a function that {need}"),
                arg.expr.span,
            )
            .with_note(format!("the supplied function {found}"))
            .with_help("check how many parameters the function declares before its body"),
        )
    }
}

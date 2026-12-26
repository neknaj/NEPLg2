use alloc::format;

use crate::diagnostic::type_display::type_name;
use crate::diagnostic::{Label, Severity};
use crate::diagnostic_codes::{DiagnosticCode, TypeDiagnosticCode};
use crate::hir::HirExprKind;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::diagnostics::type_error;
use super::model::EntryOrigin;
use super::type_expectation::TypeExpectation;
use super::{BlockChecker, StackEntry};

impl<'a> BlockChecker<'a> {
    /// Finish inference at the end of the annotated expression. Later
    /// statements must not decide an earlier call's specialization.
    pub(super) fn check_annotation_labels(
        &mut self,
        labels: &[(TypeId, Span)],
        diagnostics_start: usize,
    ) {
        let Some(&(_, span)) = labels.iter().find(|(ty, _)| {
            super::hir_finalize::type_contains_unbound_var_outside(self.ctx, *ty, &[])
        }) else {
            return;
        };
        if let Some(cause) = self.diagnostics[diagnostics_start..]
            .iter_mut()
            .find(|d| d.severity == Severity::Error)
        {
            if cause.code == DiagnosticCode::Type(TypeDiagnosticCode::GenericTypeArgsUnresolved) {
                cause.secondary.push(Label {
                    span,
                    message: Some("supply the missing type here".into()),
                });
            }
            return;
        }
        self.diagnostics.push(
            type_error(
                TypeDiagnosticCode::GenericTypeArgsUnresolved,
                "cannot infer this type from the expression",
                span,
            )
            .with_help("write a concrete type here or supply a value that determines it"),
        );
    }

    pub(super) fn apply_ascription(
        &mut self,
        stack: &mut [StackEntry],
        expectation: TypeExpectation,
    ) {
        if let Some(top) = stack.last_mut() {
            // 値を返さない式は任意の結果型と両立する。分岐の到達可能性を
            // Resource IR に伝えるため、式自身の型には never を保持する。
            if matches!(self.ctx.get_ref(self.ctx.resolve_id(top.ty)), TypeKind::Never) {
                return;
            }
            let target = expectation.target();
            let span = expectation.diagnostic_span(top.expr.span);
            let contextual_type = self.char_literal_context_type(top, target);
            if matches!(top.origin, EntryOrigin::CharLiteral) {
                top.origin = EntryOrigin::Implicit;
            }
            match contextual_type {
                Some(Ok(resolved)) => {
                    top.ty = resolved;
                    top.expr.ty = resolved;
                    return;
                }
                Some(Err(())) => {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::AnnotationMismatch,
                        "char literal does not fit in u8",
                        span,
                    ));
                    return;
                }
                None => {}
            }
            if self.ctx.unify(top.ty, target).is_err() {
                // The enclosing block verifies its own result and can point
                // to the signature that imposed the expected type.
                if expectation.is_block_result() {
                    return;
                }
                let actual = type_name(self.ctx, top.ty);
                let expected = type_name(self.ctx, target);
                let mut diagnostic = type_error(
                    TypeDiagnosticCode::AnnotationMismatch,
                    format!("expected `{expected}`, found `{actual}`"),
                    span,
                );
                if top.expr.span != span {
                    diagnostic = diagnostic.with_secondary_label(
                        top.expr.span,
                        Some(format!("this expression has type `{actual}`")),
                    );
                }
                if self.ctx.is_rigid_parameter(target) {
                    diagnostic = diagnostic.with_note(format!(
                        "the caller chooses `{expected}`, so this expression must work for every allowed type"
                    ));
                }
                self.diagnostics.push(diagnostic);
            }
            // Keep checking uses against the declared type after a failed
            // explicit annotation. An erroneous body cannot leave type checking.
            let resolved = self.ctx.resolve_id(target);
            top.ty = resolved;
            top.expr.ty = resolved;
        }
    }

    pub(super) fn char_literal_context_type(
        &self,
        entry: &StackEntry,
        target: TypeId,
    ) -> Option<Result<TypeId, ()>> {
        let (EntryOrigin::CharLiteral, HirExprKind::LiteralI32(value)) =
            (&entry.origin, &entry.expr.kind)
        else {
            return None;
        };
        let limit = char_literal_limit(self.ctx, target)?;
        Some(
            (0..=limit)
                .contains(value)
                .then(|| self.ctx.resolve_id(target))
                .ok_or(()),
        )
    }
}

/// すべての対象型が U+0000 を表現できる。宣言の検査ではこの共通部分を用いる。
pub(super) fn char_literal_limit(ctx: &TypeCtx, target: TypeId) -> Option<i32> {
    match ctx.get_ref(ctx.resolve_id(target)) {
        TypeKind::Char | TypeKind::I32 => Some(char::MAX as i32),
        TypeKind::U8 => Some(u8::MAX.into()),
        _ => None,
    }
}

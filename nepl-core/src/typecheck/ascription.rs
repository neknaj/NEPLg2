use alloc::format;

use crate::diagnostic::type_display::type_name;
use crate::diagnostic::{Label, Severity};
use crate::diagnostic_codes::{DiagnosticCode, TypeDiagnosticCode};
use crate::hir::HirExprKind;
use crate::span::Span;
use crate::types::TypeId;

use super::diagnostics::type_error;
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
            let target = expectation.target();
            let span = expectation.diagnostic_span(top.expr.span);
            match self.char_literal_context_type(top, target) {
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

    pub(super) fn char_literal_value(&self, entry: &StackEntry) -> Option<i32> {
        if !self.ctx.same_type(entry.ty, self.ctx.char()) {
            return None;
        }
        match &entry.expr.kind {
            HirExprKind::LiteralI32(value) => Some(*value),
            _ => None,
        }
    }

    pub(super) fn char_literal_context_type(
        &self,
        entry: &StackEntry,
        target: TypeId,
    ) -> Option<Result<TypeId, ()>> {
        let value = self.char_literal_value(entry)?;
        if self.ctx.same_type(target, self.ctx.i32()) {
            return Some(Ok(self.ctx.resolve_id(target)));
        }
        if self.ctx.same_type(target, self.ctx.u8()) {
            return Some(
                (0..=255)
                    .contains(&value)
                    .then(|| self.ctx.resolve_id(target))
                    .ok_or(()),
            );
        }
        None
    }
}

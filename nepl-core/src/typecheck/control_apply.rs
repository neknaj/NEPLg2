use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::diagnostic::type_display::type_name;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{HirExpr, HirExprKind};
use crate::span::Span;

use super::control_special::ControlSpecialFunction;
use super::diagnostics::type_error;
use super::{BlockChecker, StackEntry};

fn branch_result_span(expr: &HirExpr) -> Span {
    if let HirExprKind::Block(body) = &expr.kind {
        if let Some(line) = body.lines.last().filter(|line| !line.drop_result) {
            return line.expr.span;
        }
    }
    expr.span
}

pub(super) enum SpecialApplyResult {
    NotHandled,
    Handled(Option<StackEntry>),
}

impl<'a> BlockChecker<'a> {
    pub(super) fn apply_control_special_function(
        &mut self,
        func: &StackEntry,
        args: &[StackEntry],
    ) -> SpecialApplyResult {
        match &func.expr.kind {
            HirExprKind::Var(name) => match ControlSpecialFunction::from_name(name) {
                Some(ControlSpecialFunction::If) => self.apply_if_function(func, args),
                Some(ControlSpecialFunction::While) => self.apply_while_function(func, args),
                None => SpecialApplyResult::NotHandled,
            },
            _ => SpecialApplyResult::NotHandled,
        }
    }

    fn apply_if_function(&mut self, func: &StackEntry, args: &[StackEntry]) -> SpecialApplyResult {
        if args.len() != 3 {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IfArityMismatch,
                "if expects three arguments",
                func.expr.span,
            ));
            return SpecialApplyResult::Handled(None);
        }
        if self.ctx.unify(args[0].ty, self.ctx.bool()).is_err() {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IfConditionMismatch,
                "if condition must be bool",
                args[0].expr.span,
            ));
        }
        let checkpoint = self.ctx.checkpoint();
        let branch_ty = match self.ctx.unify(args[1].ty, args[2].ty) {
            Ok(ty) => {
                self.ctx.commit(checkpoint);
                ty
            }
            Err(_) => {
                self.ctx.rollback(checkpoint);
                let discarded = args[1..].iter().position(|branch| {
                    matches!(&branch.expr.kind, HirExprKind::Block(body) if body.lines.last().is_some_and(|line| {
                        line.drop_result && self.ctx.resolve_id(line.expr.ty) != self.ctx.unit()
                    }))
                });
                let (actual, other, label, other_label) = if discarded == Some(0) {
                    (&args[1], &args[2], "then", "else")
                } else {
                    (&args[2], &args[1], "else", "then")
                };
                let expected = type_name(self.ctx, other.ty);
                let found = type_name(self.ctx, actual.ty);
                let (message, help) = if discarded.is_some() {
                    (
                        alloc::format!("the final `;` makes the `{label}` branch return `unit`, expected `{expected}`"),
                        "remove the final `;` to return the last value, or make both branches return `unit`",
                    )
                } else {
                    (
                        alloc::format!("the `{label}` branch returns `{found}`, expected `{expected}`"),
                        "make the last expressions of the `then` and `else` branches produce the same type",
                    )
                };
                self.diagnostics.push(
                    type_error(
                        TypeDiagnosticCode::IfBranchesMismatch,
                        message,
                        branch_result_span(&actual.expr),
                    )
                    .with_secondary_label(
                        branch_result_span(&other.expr),
                        Some(alloc::format!("the `{other_label}` branch returns `{expected}`")),
                    )
                    .with_help(help),
                );
                // 外側の式には未確定の型を渡し、同じ原因による後続の診断を抑制する。
                self.ctx.fresh_var(None)
            }
        };
        SpecialApplyResult::Handled(Some(StackEntry {
            ty: branch_ty,
            expr: HirExpr {
                ty: branch_ty,
                kind: HirExprKind::If {
                    cond: Box::new(args[0].expr.clone()),
                    then_branch: Box::new(args[1].expr.clone()),
                    else_branch: Box::new(args[2].expr.clone()),
                },
                span: func.expr.span,
            },
            type_args: Vec::new(),
            assign: None,
            origin: Default::default(),
            auto_call: true,
        }))
    }

    fn apply_while_function(
        &mut self,
        func: &StackEntry,
        args: &[StackEntry],
    ) -> SpecialApplyResult {
        if args.len() != 2 {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::WhileArityMismatch,
                "while expects two arguments",
                func.expr.span,
            ));
            return SpecialApplyResult::Handled(None);
        }
        if self.ctx.unify(args[0].ty, self.ctx.bool()).is_err() {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::WhileConditionMismatch,
                "while condition must be bool",
                args[0].expr.span,
            ));
        }
        if self.ctx.unify(args[1].ty, self.ctx.unit()).is_err() {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::WhileBodyMismatch,
                "while body must be unit",
                args[1].expr.span,
            ));
        }
        SpecialApplyResult::Handled(Some(StackEntry {
            ty: self.ctx.unit(),
            expr: HirExpr {
                ty: self.ctx.unit(),
                kind: HirExprKind::While {
                    cond: Box::new(args[0].expr.clone()),
                    body: Box::new(args[1].expr.clone()),
                },
                span: func.expr.span,
            },
            type_args: Vec::new(),
            assign: None,
            origin: Default::default(),
            auto_call: true,
        }))
    }
}

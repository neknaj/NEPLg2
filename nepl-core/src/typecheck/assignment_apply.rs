use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;

use crate::diagnostic::type_display::type_name;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{HirExpr, HirExprKind};
use crate::span::Span;
use crate::types::{TypeId, TypeKind};

use super::diagnostics::type_error;
use super::{AssignKind, BlockChecker, FieldAccessorKind, StackEntry};

fn assignment_apply_dump_enabled() -> bool {
    #[cfg(target_os = "none")]
    {
        false
    }
    #[cfg(not(target_os = "none"))]
    {
        std::env::var("NEPL_DUMP_HIR").is_ok()
    }
}

macro_rules! assignment_apply_log {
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

macro_rules! assignment_apply_dump {
    ($($arg:tt)*) => {
        if assignment_apply_dump_enabled() {
            assignment_apply_log!($($arg)*);
        }
    };
}

impl<'a> BlockChecker<'a> {
    pub(super) fn check_mutable_place(&mut self, expr: &HirExpr, borrow_span: Span) {
        match &expr.kind {
            HirExprKind::Var(name) => {
                if let Some(binding) = self.env.lookup_hir_value(name) {
                    if !binding.mutable {
                        self.diagnostics.push(
                            type_error(
                                TypeDiagnosticCode::MutationImmutable,
                                format!("cannot mutably borrow immutable binding `{}`", binding.name),
                                borrow_span,
                            )
                            .with_secondary_label(
                                binding.span,
                                Some(format!("`{}` is declared here", binding.name)),
                            )
                            .with_help("use a shared reference to read the value, or declare a mutable binding with `let mut`"),
                        );
                    }
                }
            }
            HirExprKind::Deref(reference) => {
                let ty = self.ctx.resolve_id(reference.ty);
                if matches!(self.ctx.get_ref(ty), TypeKind::Reference(_, false)) {
                    self.diagnostics.push(
                        type_error(
                            TypeDiagnosticCode::MutationImmutable,
                            "cannot borrow through a shared reference as mutable",
                            borrow_span,
                        )
                        .with_secondary_label(
                            reference.span,
                            Some(format!("this reference has type `{}`", type_name(self.ctx, ty))),
                        )
                        .with_help("use '&*' to share the value, or obtain a mutable reference from its owner"),
                    );
                }
            }
            _ => {}
        }
    }

    /// 共有借用の対象がフィールドなら、基底から順に参照を射影する。
    /// 値の読み出しを先行させると、所有権の移動や一時領域の確保が発生する。
    fn address_of_expr(
        &mut self,
        operand: &HirExpr,
        operand_ty: TypeId,
        mutable: bool,
        span: Span,
    ) -> Option<HirExpr> {
        if let HirExprKind::Intrinsic { name, args, .. } = &operand.kind {
            if !mutable
                && FieldAccessorKind::from_intrinsic_name(name) == Some(FieldAccessorKind::Get)
            {
                if let [base, selector] = args.as_slice() {
                    let owner = self.address_of_expr(base, base.ty, false, base.span)?;
                    return self.field_access_expr(
                        FieldAccessorKind::GetRef,
                        &owner,
                        selector,
                        None,
                        span,
                    );
                }
            }
        }
        Some(HirExpr {
            ty: self.ctx.reference(operand_ty, mutable),
            kind: HirExprKind::AddrOf(Box::new(operand.clone())),
            span,
        })
    }

    pub(super) fn apply_assignment_function(
        &mut self,
        func: StackEntry,
        params: &[TypeId],
        args: Vec<StackEntry>,
        assign: AssignKind,
    ) -> Option<StackEntry> {
        if args.len() != 1 || params.len() != 1 {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::AssignmentArityMismatch,
                "assignment expects one argument",
                func.expr.span,
            ));
            return None;
        }
        let unary_span = func
            .expr
            .span
            .join(args[0].expr.span)
            .unwrap_or(func.expr.span);
        if let AssignKind::AddrOf(mutable) = assign {
            if crate::log::is_verbose() {
                assignment_apply_log!(
                    "apply_function: Reducing AddrOf, inner={:?}",
                    args[0].expr.kind
                );
            }
            if mutable {
                self.check_mutable_place(&args[0].expr, func.expr.span);
            }
            let before = self.diagnostics.len();
            let Some(expr) = self.address_of_expr(&args[0].expr, args[0].ty, mutable, unary_span) else {
                // 引数そのものを演算結果と誤認すると、後続の参照外しでも診断が発生する。
                return (self.diagnostics.len() > before).then(|| self.failed_call_result(unary_span));
            };
            return Some(StackEntry {
                ty: expr.ty,
                expr,
                type_args: Vec::new(),
                assign: None,
                origin: Default::default(),
                auto_call: true,
            });
        } else if matches!(assign, AssignKind::Deref) {
            let arg_ty = self.ctx.resolve(args[0].ty);
            let inner_ty = match self.ctx.get(arg_ty) {
                TypeKind::Reference(inner, _) => inner,
                _ => {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::DerefInvalid,
                        format!(
                            "cannot dereference non-reference type: {}",
                            self.ctx.type_to_string(arg_ty)
                        ),
                        args[0].expr.span,
                    ));
                    self.ctx.never()
                }
            };
            return Some(StackEntry {
                ty: inner_ty,
                expr: HirExpr {
                    ty: inner_ty,
                    kind: HirExprKind::Deref(Box::new(args[0].expr.clone())),
                    span: unary_span,
                },
                type_args: Vec::new(),
                assign: None,
                origin: Default::default(),
                auto_call: true,
            });
        }

        let HirExprKind::Var(name) = &func.expr.kind else {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::AssignmentUndefinedVariable,
                "expected a variable as the assignment target",
                func.expr.span,
            ));
            return None;
        };
        let value = Box::new(args[0].expr.clone());
        let kind = match assign {
            // set の対象は左辺を検査した時点で決まっている。右辺に現れる同名の宣言とは区別する。
            AssignKind::Set => HirExprKind::Set {
                name: name.clone(),
                value,
            },
            AssignKind::Let if name == "_" => HirExprKind::Let {
                name: super::model::local_name(name, func.expr.span),
                mutable: false,
                value,
            },
            AssignKind::Let => {
                let Some(binding) = self.env.lookup_mut(name) else {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::AssignmentUndefinedVariable,
                        format!("undefined variable for assignment: {}", name),
                        func.expr.span,
                    ));
                    return None;
                };
                binding.defined = true;
                assignment_apply_dump!("typecheck: marking binding defined {}", name);
                HirExprKind::Let {
                    name: binding.hir_name().into(),
                    mutable: binding.mutable,
                    value,
                }
            }
            _ => unreachable!(),
        };
        if self.ctx.unify(params[0], args[0].ty).is_err() {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::AssignmentMismatch,
                format!(
                    "expected `{}` for this assignment, found `{}`",
                    type_name(self.ctx, params[0]),
                    type_name(self.ctx, args[0].ty),
                ),
                func.expr.span,
            ));
        }
        Some(StackEntry {
            ty: self.ctx.unit(),
            expr: HirExpr {
                ty: self.ctx.unit(),
                kind,
                span: func.expr.span,
            },
            type_args: Vec::new(),
            assign: None,
            origin: Default::default(),
            auto_call: true,
        })
    }
}

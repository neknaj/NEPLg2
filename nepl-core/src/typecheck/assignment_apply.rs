use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;

use crate::diagnostic::type_display::type_name;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{HirExpr, HirExprKind};
use crate::span::Span;
use crate::types::TypeKind;

use super::diagnostics::type_error;
use super::{AssignKind, BlockChecker, StackEntry};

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

    pub(super) fn apply_assignment_function(
        &mut self,
        func: StackEntry,
        args: Vec<StackEntry>,
        assign: AssignKind,
    ) -> Option<StackEntry> {
        if args.len() != 1 {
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
            let inner_ty = args[0].ty;
            let res_ty = self.ctx.reference(inner_ty, mutable);
            return Some(StackEntry {
                ty: res_ty,
                expr: HirExpr {
                    ty: res_ty,
                    kind: HirExprKind::AddrOf(Box::new(args[0].expr.clone())),
                    span: unary_span,
                },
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
        if name == "_" && matches!(assign, AssignKind::Let) {
            return Some(StackEntry {
                ty: self.ctx.unit(),
                expr: HirExpr {
                    ty: self.ctx.unit(),
                    kind: HirExprKind::Let {
                        name: super::model::local_name(name, func.expr.span),
                        mutable: false,
                        value: Box::new(args[0].expr.clone()),
                    },
                    span: func.expr.span,
                },
                type_args: Vec::new(),
                assign: None,
                origin: Default::default(),
                auto_call: true,
            });
        }
        if let Some(b) = self.env.lookup_mut(name) {
            let b_ty = b.ty;
            let b_mut = b.mutable;
            let b_defined = b.defined;
            if let Err(_) = self.ctx.unify(b_ty, args[0].ty) {
                self.diagnostics.push(type_error(
                    TypeDiagnosticCode::AssignmentMismatch,
                    "type mismatch in assignment",
                    func.expr.span,
                ));
            }
            match assign {
                AssignKind::Let => {
                    b.defined = true;
                    b.ty = b_ty;
                    assignment_apply_dump!("typecheck: marking binding defined {}", name);
                    Some(StackEntry {
                        ty: self.ctx.unit(),
                        expr: HirExpr {
                            ty: self.ctx.unit(),
                            kind: HirExprKind::Let {
                                name: b.hir_name().into(),
                                mutable: b_mut,
                                value: Box::new(args[0].expr.clone()),
                            },
                            span: func.expr.span,
                        },
                        type_args: Vec::new(),
                        assign: None,
                        origin: Default::default(),
                        auto_call: true,
                    })
                }
                AssignKind::Set => {
                    if !b_defined {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::VariableUndefined,
                            "cannot set undefined variable",
                            func.expr.span,
                        ));
                    }
                    if !b_mut {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::MutationImmutable,
                            "variable is not mutable",
                            func.expr.span,
                        ));
                    }
                    Some(StackEntry {
                        ty: self.ctx.unit(),
                        expr: HirExpr {
                            ty: self.ctx.unit(),
                            kind: HirExprKind::Set {
                                name: b.hir_name().into(),
                                value: Box::new(args[0].expr.clone()),
                            },
                            span: func.expr.span,
                        },
                        type_args: Vec::new(),
                        assign: None,
                        origin: Default::default(),
                        auto_call: true,
                    })
                }
                _ => unreachable!(),
            }
        } else {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::AssignmentUndefinedVariable,
                format!("undefined variable for assignment: {}", name),
                func.expr.span,
            ));
            None
        }
    }
}

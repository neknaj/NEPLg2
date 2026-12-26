use alloc::boxed::Box;
use alloc::format;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use crate::diagnostic::type_display::type_name;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{HirExpr, HirExprKind};
use crate::span::Span;
use crate::types::{TypeId, TypeKind};

use super::diagnostics::type_error;
use super::{BlockChecker, FieldAccessorKind, FieldIdx, StackEntry};

pub(super) enum FieldAccessorApplyResult {
    NotHandled,
    Handled(Option<StackEntry>),
}

impl<'a> BlockChecker<'a> {
    pub(super) fn apply_field_accessor_function(
        &mut self,
        accessor: FieldAccessorKind,
        args: &[StackEntry],
        span: Span,
    ) -> FieldAccessorApplyResult {
        if args.len() != accessor.argument_count() {
            return FieldAccessorApplyResult::NotHandled;
        }
        let Some(expr) = self.field_access_expr(
            accessor,
            &args[0].expr,
            &args[1].expr,
            args.get(2).map(|arg| &arg.expr),
            span,
        ) else {
            return FieldAccessorApplyResult::NotHandled;
        };
        FieldAccessorApplyResult::Handled(Some(StackEntry {
            ty: expr.ty,
            expr,
            type_args: Vec::new(),
            assign: None,
            origin: Default::default(),
            auto_call: true,
        }))
    }

    /// 標準ライブラリ経由の呼び出しと組み込み命令に同じ型規則を適用する。
    /// フィールドの選択を HIR に残し、所有権検査に更新対象を伝える。
    pub(super) fn field_access_expr(
        &mut self,
        accessor: FieldAccessorKind,
        object: &HirExpr,
        selector: &HirExpr,
        value: Option<&HirExpr>,
        span: Span,
    ) -> Option<HirExpr> {
        let mut selector = selector.clone();
        let index = match &selector.kind {
            HirExprKind::LiteralI32(i) if *i >= 0 => FieldIdx::Index(*i as usize),
            HirExprKind::LiteralI32(_) => {
                self.diagnostics.push(type_error(
                    TypeDiagnosticCode::FieldInvalidAccess,
                    "field indices start at zero",
                    selector.span,
                ));
                return None;
            }
            HirExprKind::LiteralStr(id) => FieldIdx::Name(self.string_table.get(*id)?.clone()),
            _ => {
                let ty = self.ctx.resolve_id(object.ty);
                let base = match self.ctx.get_ref(ty) {
                    TypeKind::Reference(inner, _) => self.ctx.resolve_id(*inner),
                    _ => ty,
                };
                // core/field の多相な定義では、呼び出し側で対象の型と添字が確定する。
                if matches!(self.ctx.get_ref(base), TypeKind::Var(_)) {
                    return None;
                }
                if accessor == FieldAccessorKind::Get
                    && self.ctx.resolve_id(selector.ty) == self.ctx.i32()
                {
                    if let Some((element, _)) = crate::layout::indexed_scalar_tuple(self.ctx, ty) {
                        return Some(HirExpr {
                            ty: element,
                            kind: HirExprKind::Intrinsic {
                                name: accessor.intrinsic_name().to_string(),
                                type_args: Vec::new(),
                                args: vec![object.clone(), selector],
                            },
                            span,
                        });
                    }
                }
                let message = if accessor == FieldAccessorKind::Get {
                    "a runtime index requires an `i32` and a tuple of elements of the same scalar type"
                } else {
                    "borrowing or updating a field requires a literal name or index"
                };
                self.diagnostics.push(
                    type_error(TypeDiagnosticCode::FieldInvalidAccess, message, selector.span)
                        .with_help("write the field name as a string literal or use a zero-based integer literal"),
                );
                return None;
            }
        };
        let (base, base_ty) = match accessor {
            FieldAccessorKind::Get => (object.clone(), object.ty),
            FieldAccessorKind::GetRef => {
                let ty = self.ctx.resolve_id(object.ty);
                let TypeKind::Reference(inner, _) = self.ctx.get(ty) else {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::FieldInvalidAccess,
                        "get_ref expects a reference to a composite value",
                        object.span,
                    ));
                    return None;
                };
                (object.clone(), inner)
            }
            FieldAccessorKind::Put => self.field_update_target(object)?,
        };
        let (field_ty, _) = self.resolve_field_access(base_ty, index.clone(), accessor, span)?;
        if let FieldIdx::Name(name) = index {
            if matches!(self.ctx.get_ref(self.ctx.resolve_named_type_id(base_ty)), TypeKind::Tuple { .. }) {
                selector.kind = HirExprKind::LiteralI32(name.parse().ok()?);
                selector.ty = self.ctx.i32();
            }
        }
        let selector_span = selector.span;
        let mut args = vec![base, selector];
        let ty = match accessor {
            FieldAccessorKind::Get => field_ty,
            FieldAccessorKind::GetRef => self.ctx.reference(field_ty, false),
            FieldAccessorKind::Put => {
                let value = value?;
                if self.ctx.unify(value.ty, field_ty).is_err() {
                    let expected = type_name(self.ctx, field_ty);
                    let found = type_name(self.ctx, value.ty);
                    self.diagnostics.push(
                        type_error(
                            TypeDiagnosticCode::AssignmentMismatch,
                            format!("expected `{expected}` for this field, found `{found}`"),
                            value.span,
                        )
                        .with_secondary_label(
                            selector_span,
                            Some(format!("this field has type `{expected}`")),
                        ),
                    );
                }
                args.push(value.clone());
                self.ctx.unit()
            }
        };
        Some(HirExpr {
            ty,
            kind: HirExprKind::Intrinsic {
                name: accessor.intrinsic_name().to_string(),
                type_args: Vec::new(),
                args,
            },
            span: span
                .join(object.span)
                .and_then(|access| access.join(selector_span))
                .unwrap_or(span),
        })
    }

    /// 変数への代入と可変参照を経由する代入を、同じ参照型の式で表す。
    fn field_update_target(&mut self, object: &HirExpr) -> Option<(HirExpr, TypeId)> {
        let ty = self.ctx.resolve_id(object.ty);
        match self.ctx.get(ty) {
            TypeKind::Reference(inner, true) => return Some((object.clone(), inner)),
            TypeKind::Reference(_, false) => {
                self.diagnostics.push(
                    type_error(
                        TypeDiagnosticCode::MutationImmutable,
                        "cannot update a field through a shared reference",
                        object.span,
                    )
                    .with_help("pass a mutable binding or a mutable reference to `put`"),
                );
                return None;
            }
            _ => {}
        }
        if !matches!(object.kind, HirExprKind::Var(_) | HirExprKind::Deref(_)) {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::FieldInvalidAccess,
                "a field update requires a mutable binding or a mutable reference",
                object.span,
            ));
            return None;
        }
        self.check_mutable_place(object, object.span);
        Some((
            HirExpr {
                ty: self.ctx.reference(ty, true),
                kind: HirExprKind::AddrOf(Box::new(object.clone())),
                span: object.span,
            },
            ty,
        ))
    }
}

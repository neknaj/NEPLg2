use alloc::boxed::Box;
use alloc::format;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::function_identity::FunctionValueIdentity;
use crate::hir::{HirBlock, HirBody, HirExpr, HirExprKind, HirFunction, HirLine, HirParam};
use crate::resolve::DefId;
use crate::span::Span;
use crate::types::{TypeId, TypeKind};

use super::constructor_access::storage_construction_error;
use super::diagnostics::type_error;
use super::env::{Binding, ConstructorKind};
use super::model::{RestrictedStructConstructor, StructConstructorPolicy};
use super::struct_shape::StructConstructorShape;
use super::syntax_helpers::split_qualified_name;
use super::{BlockChecker, StackEntry};

pub(super) struct PendingStructValue {
    symbol: alloc::string::String,
    function_ty: TypeId,
    span: Span,
}

pub(super) enum ConstructorApplyResult {
    NotHandled,
    Handled(Option<StackEntry>),
}

macro_rules! constructor_apply_log {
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

impl<'a> BlockChecker<'a> {
    /// 関数値として選択された構築子だけに HIR の本体を与える。宣言時の型引数を
    /// 保持することで、異なる具体型への適用にも通常の単相化を利用する。
    pub(super) fn register_constructor_value(
        &mut self,
        binding: &Binding,
        identity: &mut FunctionValueIdentity,
        span: Span,
    ) -> Option<()> {
        let symbol = identity.symbol();
        let Some(declaration) = self
            .env
            .lookup_all_callables(symbol)
            .into_iter()
            .find(|candidate| candidate.kind.constructor() == binding.kind.constructor())
        else {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::FunctionValueUnresolvedIdentity,
                format!("cannot find the declaration of '{symbol}'"),
                span,
            ));
            return None;
        };
        let declaration_span = declaration.span;
        let func_ty = declaration.ty;
        let TypeKind::Function {
            type_params,
            params,
            result,
            effect,
        } = self.ctx.get(func_ty)
        else {
            return None;
        };
        let parameters: Vec<_> = params
            .iter()
            .enumerate()
            .map(|(i, &ty)| HirParam {
                name: format!("arg{i}"),
                ty,
                mutable: false,
            })
            .collect();
        let arguments: Vec<_> = parameters
            .iter()
            .map(|param| StackEntry {
                ty: param.ty,
                expr: HirExpr {
                    ty: param.ty,
                    kind: HirExprKind::Var(param.name.clone()),
                    span,
                },
                type_args: Vec::new(),
                assign: None,
                origin: Default::default(),
                auto_call: false,
            })
            .collect();

        // 同じ本体を再利用する場合にも、構築権限は参照位置ごとに検査する。
        let construction = match self.apply_constructor_function(
            symbol,
            &arguments,
            &params,
            &type_params,
            &params,
            result,
            span,
        ) {
            ConstructorApplyResult::Handled(value) => value?,
            ConstructorApplyResult::NotHandled => {
                self.diagnostics.push(type_error(
                    TypeDiagnosticCode::FunctionValueUnresolvedIdentity,
                    format!("cannot resolve the constructor for '{symbol}'"),
                    span,
                ));
                return None;
            }
        };
        if binding.kind.constructor() == Some(ConstructorKind::Struct) && !type_params.is_empty() {
            self.pending_struct_values.push(PendingStructValue {
                symbol: symbol.to_string(),
                function_ty: identity.function_ty,
                span,
            });
        }
        self.constructor_functions
            .entry(symbol.to_string())
            .or_insert_with(|| HirFunction {
                doc: None,
                name: symbol.to_string(),
                origin_name: symbol.to_string(),
                raw_memory_op: None,
                func_ty,
                params: parameters,
                result,
                effect,
                body: HirBody::Block(HirBlock {
                    lines: vec![HirLine {
                        expr: construction.expr,
                        drop_result: false,
                    }],
                    ty: result,
                    span,
                }),
                span: declaration_span,
            });
        identity.def_id = DefId::from_span(declaration_span);
        Some(())
    }

    pub(super) fn apply_constructor_function(
        &mut self,
        name: &str,
        args: &[StackEntry],
        c_params: &[TypeId],
        resolved_args: &[TypeId],
        user_params: &[TypeId],
        c_result: TypeId,
        span: Span,
    ) -> ConstructorApplyResult {
        if let Some((enm, var)) = split_qualified_name(name) {
            if let Some(result) = self.apply_enum_constructor(
                enm,
                var,
                name,
                args,
                c_params,
                resolved_args,
                user_params,
                c_result,
                span,
            ) {
                return ConstructorApplyResult::Handled(result);
            }
        }
        if let Some(result) =
            self.apply_struct_constructor(name, args, c_params, resolved_args, span)
        {
            return ConstructorApplyResult::Handled(result);
        }
        ConstructorApplyResult::NotHandled
    }

    fn apply_enum_constructor(
        &mut self,
        enm: &str,
        var: &str,
        name: &str,
        args: &[StackEntry],
        c_params: &[TypeId],
        resolved_args: &[TypeId],
        user_params: &[TypeId],
        c_result: TypeId,
        span: Span,
    ) -> Option<Option<StackEntry>> {
        let enum_ty = self.enums.get(enm).and_then(|info| {
            info.variants
                .iter()
                .any(|v| v.name == var)
                .then_some(info.ty)
        })?;
        if crate::log::is_verbose() {
            constructor_apply_log!(
                "enum ctor apply: enum={} variant={} name={} resolved_args=[{}] user_params=[{}] arg_tys=[{}] c_result={}",
                enm,
                var,
                name,
                resolved_args
                    .iter()
                    .map(|ty| self.ctx.type_to_string(*ty))
                    .collect::<Vec<_>>()
                    .join(", "),
                user_params
                    .iter()
                    .map(|ty| self.ctx.type_to_string(*ty))
                    .collect::<Vec<_>>()
                    .join(", "),
                args.iter()
                    .map(|arg| self.ctx.type_to_string(arg.ty))
                    .collect::<Vec<_>>()
                    .join(", "),
                self.ctx.type_to_string(c_result)
            );
        }
        if c_params.len() == 1 && args.len() != 1 {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::ArgumentArityMismatch,
                "constructor expects one argument",
                span,
            ));
            return Some(None);
        }
        if c_params.is_empty() && !args.is_empty() {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::ArgumentArityMismatch,
                "constructor takes no arguments",
                span,
            ));
            return Some(None);
        }
        let payload_expr = if c_params.len() == 1 {
            args.first().map(|a0| Box::new(a0.expr.clone()))
        } else {
            None
        };
        let type_args = resolved_args.to_vec();
        let applied_ty = if type_args.is_empty() {
            enum_ty
        } else {
            self.ctx.apply(enum_ty, type_args.clone())
        };
        Some(Some(StackEntry {
            ty: applied_ty,
            expr: HirExpr {
                ty: applied_ty,
                kind: HirExprKind::EnumConstruct {
                    name: enm.to_string(),
                    variant: var.to_string(),
                    type_args,
                    payload: payload_expr,
                },
                span,
            },
            type_args: Vec::new(),
            assign: None,
            origin: Default::default(),
            auto_call: true,
        }))
    }

    /// 型引数を推論する前の宣言型から、格納する値の所有権は確定しない。
    /// 関数値の型が確定した後に、直接構築と同じ条件を参照位置で検査する。
    pub(super) fn check_pending_struct_values(&mut self) {
        for pending in core::mem::take(&mut self.pending_struct_values) {
            let ty = self.ctx.resolve_id(pending.function_ty);
            if let TypeKind::Function { params, result, .. } = self.ctx.get(ty) {
                self.struct_constructor_allowed(&pending.symbol, result, &params, pending.span);
            }
        }
    }

    fn struct_constructor_allowed(
        &mut self,
        name: &str,
        applied_ty: TypeId,
        c_params: &[TypeId],
        span: Span,
    ) -> bool {
        let info = &self.structs[name];
        let constructor_policy = info.constructor_policy;

        match constructor_policy {
            StructConstructorPolicy::Public => {}
            StructConstructorPolicy::RawMemoryBoundaryOnly(restricted) => {
                if !self.raw_memory_structural_boundary_allowed(span) {
                    let (code, message) = match restricted {
                        RestrictedStructConstructor::OwnerToken => (
                            TypeDiagnosticCode::OwnerTokenConstructorRestricted,
                            "owner token constructor is restricted to compiler memory boundary",
                        ),
                        RestrictedStructConstructor::RawPointer => (
                            TypeDiagnosticCode::RawPointerConstructorRestricted,
                            "raw pointer constructor is restricted to compiler memory boundary",
                        ),
                    };
                    self.diagnostics.push(type_error(code, message, span));
                    return false;
                }
            }
            StructConstructorPolicy::OwnerBackedAggregateBoundaryOnly => {}
        }
        if let Some(error) = storage_construction_error(
            self.ctx,
            self.structs,
            self.source_map,
            name,
            applied_ty,
            c_params.iter().copied(),
            span,
        ) {
            self.diagnostics.push(error);
            return false;
        }
        true
    }

    fn apply_struct_constructor(
        &mut self,
        name: &str,
        args: &[StackEntry],
        c_params: &[TypeId],
        resolved_args: &[TypeId],
        span: Span,
    ) -> Option<Option<StackEntry>> {
        let Some(info) = self.structs.get(name) else {
            return None;
        };
        let struct_ty = info.ty;
        let constructor_shape = info.constructor_shape;
        let type_args = resolved_args.to_vec();
        let applied_ty = if type_args.is_empty() {
            struct_ty
        } else {
            self.ctx.apply(struct_ty, type_args.clone())
        };
        if !self.struct_constructor_allowed(name, applied_ty, c_params, span) {
            return Some(None);
        }
        if args.len() != c_params.len() {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::ArgumentArityMismatch,
                "struct constructor arity mismatch",
                span,
            ));
            return Some(None);
        }
        let field_exprs = match constructor_shape {
            StructConstructorShape::UnitLikeTag => {
                vec![HirExpr {
                    ty: self.ctx.unit(),
                    kind: HirExprKind::Unit,
                    span,
                }]
            }
            StructConstructorShape::FieldList => args.iter().map(|a| a.expr.clone()).collect(),
        };
        Some(Some(StackEntry {
            ty: applied_ty,
            expr: HirExpr {
                ty: applied_ty,
                kind: HirExprKind::StructConstruct {
                    name: name.to_string(),
                    type_args,
                    fields: field_exprs,
                },
                span,
            },
            type_args: Vec::new(),
            assign: None,
            origin: Default::default(),
            auto_call: true,
        }))
    }
}

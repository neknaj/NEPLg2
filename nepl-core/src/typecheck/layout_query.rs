//! 型だけを指定する問い合わせでは、戻り値の i32 から対象の型を推論できない。

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::TypeExpr;
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::qualified_name::member_tail;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::diagnostics::type_error;
use super::type_expr::{type_from_annotation, type_from_expr, undeclared_type_name};
use super::{BlockChecker, CoreIntrinsicKind};

pub(super) fn is_layout_query(name: &str) -> bool {
    matches!(
        CoreIntrinsicKind::from_intrinsic_name(member_tail(name)),
        Some(CoreIntrinsicKind::SizeOf | CoreIntrinsicKind::AlignOf)
    )
}

fn cannot_infer_target(name: &str, span: Span) -> Diagnostic {
    type_error(
        TypeDiagnosticCode::GenericTypeArgsUnresolved,
        format!("cannot infer the type queried by `{name}` from its `i32` result"),
        span,
    )
}

pub(super) fn missing_target(name: &str, span: Span, function_value: bool) -> Diagnostic {
    let prefix = if function_value { "@" } else { "" };
    cannot_infer_target(name, span).with_help(format!(
        "specify a concrete type or a declared type parameter, for example `{prefix}{name} %i32`"
    ))
}

impl BlockChecker<'_> {
    /// 通常の型引数は値引数と結果の型を使って解決する。レイアウトの問い合わせでは、
    /// 宣言済みの型パラメータと、この時点で型が決まっているラベルを使用できる。
    pub(super) fn explicit_type_arguments(
        &mut self,
        name: &str,
        args: &[TypeExpr],
        fallback: Span,
    ) -> Vec<TypeId> {
        if args.len() != 1 || !is_layout_query(name) {
            return args
                .iter()
                .map(|arg| type_from_expr(self.ctx, self.labels, arg))
                .collect();
        }
        let arg = &args[0];
        let mut labels = Vec::new();
        let target = type_from_annotation(self.ctx, self.labels, arg, &mut |ty, span| {
            labels.push((ty, span))
        });
        let Some(missing) = invalid_layout_type(self.ctx, target, &mut BTreeSet::new()) else {
            return vec![target];
        };
        let location = |span: Span| if span.is_empty() { fallback } else { span };
        let code = TypeDiagnosticCode::GenericTypeArgsUnresolved;
        let error = if let Some(unknown) = undeclared_type_name(self.ctx, missing) {
            let help = if self.labels.get(unknown).is_some() {
                format!("write `.{unknown}` to refer to the type label in scope")
            } else {
                format!("declare or import `{unknown}` before querying its layout")
            };
            type_error(
                code,
                format!("unknown type `{unknown}` in `{name}`"),
                location(arg.span()),
            )
            .with_help(help)
        } else if let Some((_, span)) = labels
            .into_iter()
            .find(|(ty, _)| self.ctx.resolve_id(*ty) == missing)
        {
            cannot_infer_target(name, location(span))
                .with_help("write a concrete type here or use a declared type parameter")
        } else {
            type_error(
                code,
                format!("the type queried by `{name}` contains an unresolved type"),
                location(arg.span()),
            )
            .with_help("use a concrete type or a declared type parameter in the field or variant")
        };
        self.diagnostics.push(error);
        vec![target]
    }
}

/// 集成型の定義は一度だけ訪れる。宣言した型パラメータの ID は検査済みとし、
/// 型の適用箇所では実際に渡された型を別途調べる。
fn invalid_layout_type(ctx: &TypeCtx, ty: TypeId, seen: &mut BTreeSet<TypeId>) -> Option<TypeId> {
    let ty = ctx.resolve_named_type_id(ty);
    match ctx.get_ref(ty) {
        TypeKind::Named(_) => undeclared_type_name(ctx, ty).map(|_| ty),
        TypeKind::Var(_) if !ctx.is_rigid_parameter(ty) && !seen.contains(&ty) => Some(ty),
        TypeKind::Struct {
            type_params,
            fields,
            ..
        } if seen.insert(ty) => {
            seen.extend(type_params);
            fields
                .iter()
                .find_map(|&field| invalid_layout_type(ctx, field, seen))
        }
        TypeKind::Enum {
            type_params,
            variants,
            ..
        } if seen.insert(ty) => {
            seen.extend(type_params);
            variants
                .iter()
                .filter_map(|v| v.payload)
                .find_map(|payload| invalid_layout_type(ctx, payload, seen))
        }
        TypeKind::Apply { base, args } => invalid_layout_type(ctx, *base, seen).or_else(|| {
            args.iter()
                .find_map(|&arg| invalid_layout_type(ctx, arg, seen))
        }),
        TypeKind::Tuple { items } => items
            .iter()
            .find_map(|&item| invalid_layout_type(ctx, item, seen)),
        TypeKind::Function { params, result, .. } => params
            .iter()
            .find_map(|&param| invalid_layout_type(ctx, param, seen))
            .or_else(|| invalid_layout_type(ctx, *result, seen)),
        TypeKind::Box(inner) | TypeKind::Reference(inner, _) => {
            invalid_layout_type(ctx, *inner, seen)
        }
        _ => None,
    }
}

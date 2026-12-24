use alloc::format;
use alloc::vec::Vec;

use crate::ast::{FnBody, FnDef, Ident, PrefixExpr, PrefixItem, Stmt, Symbol};
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::ResolveDiagnosticCode;
use crate::resolve::ImportResolution;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::diagnostics::{resolve_error, resolve_warning};
use super::env::{same_callable_signature_and_bounds, Binding, BindingKind, Env};
use super::{BoundEnv, FieldAccessorKind};

pub(super) enum Declaration<'a> {
    Value(&'static str),
    Function {
        ty: TypeId,
        bounds: &'a BoundEnv,
        types: &'a TypeCtx,
    },
}

/// 名前解決時と同じ可視範囲で、宣言が隠す定義を検索する。
/// 関数同士ではシグネチャと型制約が一致する候補だけを検査する。
pub(super) fn check_shadow(
    diagnostics: &mut Vec<Diagnostic>,
    env: &Env,
    imports: &ImportResolution,
    id: &Ident,
    declaration: Declaration<'_>,
    no_shadow: bool,
) -> bool {
    let names = imports.unqualified_lookup_names(id.span.file_id.0, &id.name);
    let mut outer = None;
    for (depth, scope) in env.scopes.iter().rev().enumerate() {
        for binding in scope
            .values
            .iter()
            .rev()
            .chain(scope.callables.iter().rev())
        {
            if !binding.defined
                || binding.span == id.span
                || !names.contains(&binding.name)
                || !super::name_lookup::visible_unqualified(imports, id, binding)
            {
                continue;
            }
            let same_signature = match (&declaration, &binding.kind) {
                (Declaration::Function { ty, bounds, types }, BindingKind::Func { .. }) => {
                    if !same_callable_signature_and_bounds(types, binding, *ty, bounds) {
                        continue;
                    }
                    true
                }
                _ => false,
            };
            if binding.no_shadow || no_shadow {
                let (code, message) = if binding.no_shadow {
                    (
                        ResolveDiagnosticCode::ShadowNoShadowViolation,
                        format!(
                            "cannot hide `{}` because its declaration uses `noshadow`",
                            id.name
                        ),
                    )
                } else {
                    (
                        ResolveDiagnosticCode::ShadowNoShadowConflict,
                        format!(
                            "`noshadow` requires a new name, but `{}` is already visible",
                            id.name
                        ),
                    )
                };
                diagnostics.push(
                    resolve_error(code, message, id.span)
                        .with_secondary_label(
                            binding.span,
                            Some("previous declaration is here".into()),
                        )
                        .with_help(
                            "choose another name or import the previous declaration under an alias",
                        ),
                );
                return false;
            }
            // 同一ファイル内の関数の再定義は、シグネチャの登録時に診断する。
            if depth > 0 && !same_signature && outer.is_none() {
                outer = Some(binding);
            }
        }
    }
    if let Some(binding) = outer {
        let kind = match declaration {
            Declaration::Value(kind) => kind,
            Declaration::Function { .. } => "function",
        };
        let hidden = match binding.kind {
            BindingKind::Var(_) => "binding",
            BindingKind::Func { .. } => "function",
        };
        let origin = if binding.span.file_id == id.span.file_id {
            "an outer"
        } else {
            "an imported"
        };
        diagnostics.push(
            resolve_warning(
                ResolveDiagnosticCode::ShadowOuterDefinition,
                format!("this {kind} `{}` shadows {origin} {hidden}", id.name),
                id.span,
            )
            .with_secondary_label(
                binding.span,
                Some(format!("`{}` is defined here", binding.name)),
            ),
        );
    }
    true
}

pub(super) fn find_same_signature_func_in_file<'a>(
    env: &'a Env,
    name: &str,
    ty: TypeId,
    type_param_bounds: &BoundEnv,
    span: Span,
    ctx: &TypeCtx,
) -> Option<&'a Binding> {
    env.lookup_all_callables(name).into_iter().find(|b| {
        b.span != span
            && b.span.file_id == span.file_id
            && matches!(b.kind, BindingKind::Func { .. })
            && same_callable_signature_and_bounds(ctx, b, ty, type_param_bounds)
    })
}

pub(super) fn find_invalid_same_file_overload<'a>(
    env: &'a Env,
    name: &str,
    arity: usize,
    span: Span,
) -> Option<&'a Binding> {
    if span.file_id.0 != 0 {
        return None;
    }
    env.lookup_all_callables(name).into_iter().find(|b| {
        if b.span.file_id != span.file_id {
            return false;
        }
        let BindingKind::Func {
            arity: existing_arity,
            ..
        } = b.kind
        else {
            return false;
        };
        existing_arity != arity
    })
}

pub(super) fn type_shape_specificity(ctx: &TypeCtx, ty: TypeId) -> usize {
    match ctx.get(ctx.resolve_id(ty)) {
        TypeKind::Var(_) => 0,
        TypeKind::Unit
        | TypeKind::I32
        | TypeKind::U8
        | TypeKind::F32
        | TypeKind::Bool
        | TypeKind::Char
        | TypeKind::Str
        | TypeKind::Never
        | TypeKind::Named(_) => 2,
        TypeKind::Enum { .. } | TypeKind::Struct { .. } => 3,
        TypeKind::Apply { base, args } => {
            4 + type_shape_specificity(ctx, base)
                + args
                    .iter()
                    .map(|arg| type_shape_specificity(ctx, *arg))
                    .sum::<usize>()
        }
        TypeKind::Tuple { items } => {
            1 + items
                .iter()
                .map(|item| type_shape_specificity(ctx, *item))
                .sum::<usize>()
        }
        TypeKind::Function { params, result, .. } => {
            1 + params
                .iter()
                .map(|param| type_shape_specificity(ctx, *param))
                .sum::<usize>()
                + type_shape_specificity(ctx, result)
        }
        TypeKind::Box(inner) | TypeKind::Reference(inner, _) => {
            1 + type_shape_specificity(ctx, inner)
        }
    }
}

/// ユーザーが渡す引数の型から候補の具体度を求める。
/// 戻り値の型は、期待型との照合に用いる。具体度の計算からは除外する。
pub(super) fn function_user_param_specificity(
    ctx: &TypeCtx,
    ty: TypeId,
    user_arity: usize,
) -> usize {
    match ctx.get(ctx.resolve_id(ty)) {
        TypeKind::Function { params, .. } => {
            let capture_len = params.len().saturating_sub(user_arity);
            let user_params = &params[capture_len..];
            user_params
                .iter()
                .map(|param| type_shape_specificity(ctx, *param))
                .sum::<usize>()
        }
        _ => 0,
    }
}

pub(super) fn detect_field_accessor_fn(def: &FnDef) -> Option<FieldAccessorKind> {
    let FnBody::Parsed(block) = &def.body else {
        return None;
    };
    if block.items.len() != 1 {
        return None;
    }
    let expr = match &block.items[0] {
        Stmt::Expr(expr) | Stmt::ExprSemi(expr, _) => expr,
        _ => return None,
    };
    match expr.items.as_slice() {
        [PrefixItem::Intrinsic(intrin, _)] => {
            let kind = FieldAccessorKind::from_intrinsic_name(intrin.name.as_str())?;
            if kind.argument_count() != def.params.len() || intrin.args.len() != def.params.len() {
                return None;
            }
            if intrin
                .args
                .iter()
                .zip(def.params.iter())
                .all(|(arg, param)| intrinsic_arg_is_same_param(arg, param.name.as_str()))
            {
                Some(kind)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn intrinsic_arg_is_same_param(arg: &PrefixExpr, param_name: &str) -> bool {
    match arg.items.as_slice() {
        [PrefixItem::Symbol(Symbol::Ident(ident, type_args, forced_value))] => {
            ident.name == param_name && type_args.is_empty() && !*forced_value
        }
        _ => false,
    }
}

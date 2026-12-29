use alloc::format;
use alloc::vec::Vec;

use crate::ast::{FnBody, FnDef, Ident, PrefixExpr, PrefixItem, Stmt, Symbol};
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::{ResolveDiagnosticCode, TypeDiagnosticCode};
use crate::resolve::ImportResolution;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::ascription::char_literal_limit;
use super::diagnostics::{resolve_error, resolve_warning, type_error};
use super::env::{same_callable_signature_and_bounds, Binding, BindingKind, Env};
use super::integer::IntegerRepr;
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
    let value_precedes = |binding: &Binding| matches!(
        (&declaration, &binding.kind),
        (Declaration::Function { .. }, BindingKind::Var(_))
    );
    for (depth, scope) in env.scopes.iter().rev().enumerate() {
        for binding in scope.shadow_candidates(&names) {
            if !binding.defined
                || binding.span == id.span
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
                        if value_precedes(binding) {
                            format!("the `noshadow` binding reserves the name `{}`", id.name)
                        } else {
                            format!("cannot hide `{}` because its declaration uses `noshadow`", id.name)
                        },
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
        let message = if value_precedes(binding) {
            format!("{origin} binding named `{}` takes precedence over this function", id.name)
        } else {
            format!("this {kind} `{}` shadows {origin} {hidden}", id.name)
        };
        diagnostics.push(
            resolve_warning(ResolveDiagnosticCode::ShadowOuterDefinition, message, id.span)
            .with_secondary_label(
                binding.span,
                Some(format!("`{}` is defined here", binding.name)),
            ),
        );
    }
    true
}

/// 同じスコープの同名候補だけを照合する。外側の関数は遮蔽の検査には
/// 使うが、内側の宣言を登録する際に書き換えない。
pub(super) fn prepare_function(
    diagnostics: &mut Vec<Diagnostic>,
    env: &mut Env,
    imports: &ImportResolution,
    ctx: &mut TypeCtx,
    name: &Ident,
    no_shadow: bool,
    arity: usize,
    ty: TypeId,
    bounds: &BoundEnv,
) -> bool {
    if let Some(value) = env.lookup_current_value(&name.name).filter(|v| v.defined) {
        diagnostics.push(
            resolve_error(
                ResolveDiagnosticCode::ItemNameConflict,
                format!("a value named `{}` is already defined in this scope", name.name),
                name.span,
            )
            .with_secondary_label(value.span, Some("the value is declared here".into())),
        );
        return false;
    }
    if let Some(prev) = find_same_signature_func_in_file(
        env, &name.name, ty, bounds, name.span, ctx,
    ) {
        diagnostics.push(
            resolve_warning(
                ResolveDiagnosticCode::ShadowSameSignatureCallable,
                format!("this declaration of `{}` replaces a function with the same signature", name.name),
                name.span,
            )
            .with_secondary_label(
                prev.span,
                Some("previous definition with the same signature".into()),
            ),
        );
    }
    if let Some((prev, other)) = find_invalid_same_file_overload(
        env, &name.name, arity, ty, name.span, ctx,
    ) {
        diagnostics.push(
            type_error(
                TypeDiagnosticCode::OverloadAmbiguous,
                format!(
                    "cannot tell where a call to `{}` ends because its {}-argument and {}-argument forms accept the same leading arguments",
                    name.name, other, arity
                ),
                name.span,
            )
            .with_secondary_label(
                prev.span,
                Some(format!("the {other}-argument form is declared here")),
            )
            .with_help(
                "use distinct argument types before the shorter call ends, or give the operations different names",
            ),
        );
        return false;
    }
    if !check_shadow(
        diagnostics,
        env,
        imports,
        name,
        Declaration::Function { ty, bounds, types: ctx },
        no_shadow,
    ) {
        return false;
    }
    env.remove_duplicate_func_in_file(&name.name, ty, bounds, name.span, ctx);
    true
}

fn find_same_signature_func_in_file<'a>(
    env: &'a Env,
    name: &str,
    ty: TypeId,
    type_param_bounds: &BoundEnv,
    span: Span,
    ctx: &TypeCtx,
) -> Option<&'a Binding> {
    env.scopes.last()?.callables_named(name).find(|b| {
        b.defined && b.span != span
            && b.span.file_id == span.file_id
            && matches!(b.kind, BindingKind::Func { .. })
            && same_callable_signature_and_bounds(ctx, b, ty, type_param_bounds)
    })
}

fn find_invalid_same_file_overload<'a>(
    env: &'a Env,
    name: &str,
    arity: usize,
    ty: TypeId,
    span: Span,
    ctx: &mut TypeCtx,
) -> Option<(&'a Binding, usize)> {
    env.scopes.last()?.callables_named(name).find_map(|b| {
        if !b.defined || b.span.file_id != span.file_id {
            return None;
        }
        let BindingKind::Func {
            arity: existing_arity,
            ..
        } = b.kind
        else {
            return None;
        };
        (existing_arity != arity && argument_prefixes_overlap(ctx, ty, b.ty))
            .then_some((b, existing_arity))
    })
}

/// 前置記法では、短い候補の全引数を長い候補も受理すると、外側の呼び出しに渡す引数の位置が定まらない。
/// 両方の型変数を独立に具体化し、仮の単一化の結果を次の候補に引き継がない。
fn argument_prefixes_overlap(ctx: &mut TypeCtx, left: TypeId, right: TypeId) -> bool {
    let checkpoint = ctx.checkpoint();
    let (left, ..) = ctx.instantiate(left);
    let (right, ..) = ctx.instantiate(right);
    let overlap = match (ctx.get(left), ctx.get(right)) {
        (TypeKind::Function { params: a, .. }, TypeKind::Function { params: b, .. }) => {
            prefixes_accept_common_arguments(ctx, a, b)
        }
        _ => false,
    };
    ctx.rollback(checkpoint);
    overlap
}

/// 文字と整数のリテラルはそれぞれ共通の字面を持つ型の組に適合する。
/// 例えば `.T` と `Vec .T` を `i64` と `Vec i32` に照合するときは、
/// 先に `Vec` の要素型を確定し、残った組に共通の整数を渡せるか調べる。
fn prefixes_accept_common_arguments(
    ctx: &mut TypeCtx,
    left: Vec<TypeId>,
    right: Vec<TypeId>,
) -> bool {
    let mut pairs: Vec<_> = left.into_iter().zip(right).collect();
    loop {
        let mut remaining = 0;
        for i in 0..pairs.len() {
            let (x, y) = pairs[i];
            let literal_kinds = |ty| {
                let variable = matches!(ctx.get_ref(ctx.resolve_id(ty)), TypeKind::Var(_));
                (
                    variable || char_literal_limit(ctx, ty).is_some(),
                    variable || IntegerRepr::of(ctx, ty).is_some(),
                )
            };
            let (x_char, x_integer) = literal_kinds(x);
            let (y_char, y_integer) = literal_kinds(y);
            if (x_char && y_char) || (x_integer && y_integer) {
                pairs[remaining] = (x, y);
                remaining += 1;
            } else if ctx.unify(x, y).is_err() {
                return false;
            }
        }
        // 残った型変数には、文字 U+0000 と整数 0 の両方を表せる i32 を代入できる。
        if remaining == pairs.len() {
            return true;
        }
        pairs.truncate(remaining);
    }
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

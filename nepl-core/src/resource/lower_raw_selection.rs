use crate::hir::selected_definitions::{single_return, ungroup};
use crate::hir::{HirExpr, HirExprKind, HirFunction, HirMatchPattern};
use crate::types::TypeKind;

use super::lower::LoweringEnvironment;
use super::lower_raw_address_return_util::function_param_index;
use super::model::{Place, PlaceProjection};
use super::variant_name::{normalize_variant_name, variant_names_match};

/// 関数本体が引数の選択だけを行い、実引数から分岐先が決まる場合に限り、
/// 戻り値と同じアドレスを表す引数またはペイロードを返す。
pub(super) fn selected_raw_argument(
    function: &HirFunction,
    args: &[HirExpr],
    places: &[Place],
    env: &LoweringEnvironment,
) -> Option<Place> {
    let mut expr = single_return(function)?;
    let mut selected = false;
    loop {
        match &expr.kind {
            HirExprKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let index = argument_index(function, cond)?;
                let HirExprKind::LiteralBool(value) = &args.get(index)?.kind else {
                    return None;
                };
                expr = ungroup(if *value { then_branch } else { else_branch })?;
                selected = true;
            }
            HirExprKind::Match { scrutinee, arms } => {
                let index = argument_index(function, scrutinee)?;
                let variant = actual_variant(args.get(index)?, env)?;
                let arm = arms.iter().find(|arm| match &arm.pattern {
                    HirMatchPattern::Variant(name) => variant_names_match(name, variant),
                    HirMatchPattern::Wildcard => true,
                    _ => false,
                })?;
                let body = ungroup(&arm.body)?;
                let HirExprKind::Var(name) = &body.kind else {
                    return None;
                };
                if arm.bind_local.as_ref() == Some(name) {
                    let ty = arm.bind_ty?;
                    if !matches!(env.types.get_ref(env.types.resolve_id(ty)), TypeKind::I32) {
                        return None;
                    }
                    return Some(places.get(index)?.clone().with_projection(
                        PlaceProjection::EnumPayload {
                            variant: normalize_variant_name(variant),
                        },
                        ty,
                    ));
                }
                return places.get(function_param_index(function, name)?).cloned();
            }
            HirExprKind::Var(name) if selected => {
                return places.get(function_param_index(function, name)?).cloned();
            }
            _ => return None,
        }
    }
}

fn argument_index(function: &HirFunction, expr: &HirExpr) -> Option<usize> {
    let HirExprKind::Var(name) = &expr.kind else {
        return None;
    };
    function_param_index(function, name)
}

fn actual_variant<'a>(expr: &'a HirExpr, env: &'a LoweringEnvironment) -> Option<&'a str> {
    let expr = match &expr.kind {
        HirExprKind::Call { callee, .. } => single_return(env.function(callee)?)?,
        _ => expr,
    };
    match &expr.kind {
        HirExprKind::EnumConstruct { variant, .. } => Some(variant),
        _ => None,
    }
}

use alloc::string::String;

use crate::hir::{HirExpr, HirExprKind, HirFunction};

use super::lower::LoweringEnvironment;
use super::lower_raw_address::{i32_const_from_actual_arg, i32_const_from_expr};
use super::lower_raw_address_offset::RawAddressOffset;
use super::model::Place;

pub(super) fn raw_address_offset_from_return_expr(
    expr: &HirExpr,
    function: &HirFunction,
    hir_args: &[HirExpr],
    arg_places: &[Place],
    env: &LoweringEnvironment,
) -> RawAddressOffset {
    if let Some(value) = i32_const_from_return_expr(expr, function, hir_args, env) {
        return RawAddressOffset::Known(i64::from(value));
    }
    match &expr.kind {
        HirExprKind::Var(name) => {
            let Some(index) = function_param_index(function, name) else {
                return RawAddressOffset::Unknown;
            };
            arg_places
                .get(index)
                .map(RawAddressOffset::symbolic)
                .unwrap_or(RawAddressOffset::Unknown)
        }
        _ => RawAddressOffset::Unknown,
    }
}

pub(super) fn function_param_index(function: &HirFunction, name: &str) -> Option<usize> {
    function.params.iter().position(|param| param.name == name)
}

pub(super) fn literal_field_name<'a>(
    env: &'a LoweringEnvironment,
    expr: &HirExpr,
) -> Option<&'a str> {
    match &expr.kind {
        HirExprKind::LiteralStr(index) => {
            env.string_literals.get(*index as usize).map(String::as_str)
        }
        _ => None,
    }
}

pub(super) fn i32_const_from_return_expr(
    expr: &HirExpr,
    function: &HirFunction,
    hir_args: &[HirExpr],
    env: &LoweringEnvironment,
) -> Option<i32> {
    i32_const_from_expr(expr, env, &|name| {
        let index = function_param_index(function, name)?;
        i32_const_from_actual_arg(hir_args.get(index)?, env)
    })
}

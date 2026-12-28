use crate::hir::{HirExpr, HirExprKind};
use crate::types::TypeCtx;

use super::scalar_definition::ScalarDefinitions;

use super::{model::ResourceOffset, scalar_primitive::I32ArithmeticPrimitive};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AddressProjectionPrimitive {
    Add,
    Sub,
}

impl AddressProjectionPrimitive {
    pub(super) fn from_intrinsic(name: &str) -> Option<Self> {
        Self::from_arithmetic(I32ArithmeticPrimitive::from_codegen_intrinsic_name(name)?)
    }

    fn from_arithmetic(arithmetic: I32ArithmeticPrimitive) -> Option<Self> {
        match arithmetic {
            I32ArithmeticPrimitive::Add => Some(Self::Add),
            I32ArithmeticPrimitive::Sub => Some(Self::Sub),
            I32ArithmeticPrimitive::Mul => None,
        }
    }
}

pub(super) fn non_negative_i32_literal(expr: &HirExpr) -> Option<usize> {
    match expr.kind {
        HirExprKind::LiteralI32(value) if value >= 0 => Some(value as usize),
        _ => None,
    }
}

pub(super) fn intrinsic_is_address_projection(name: &str) -> bool {
    AddressProjectionPrimitive::from_intrinsic(name) == Some(AddressProjectionPrimitive::Add)
}

pub(super) fn compiler_field_address_base_and_offset<'a>(
    expr: &'a HirExpr,
    scalars: &ScalarDefinitions<'_>,
    types: &TypeCtx,
) -> Option<(&'a HirExpr, usize)> {
    match &expr.kind {
        HirExprKind::Intrinsic { name, args, .. }
            if intrinsic_is_address_projection(name) && args.len() == 2 =>
        {
            let offset = non_negative_i32_literal(&args[1])?;
            Some((&args[0], offset))
        }
        HirExprKind::Call { callee, args }
            if scalars.arithmetic(callee, args, expr.ty, types)
                == Some(I32ArithmeticPrimitive::Add) =>
        {
            let offset = non_negative_i32_literal(&args[1])?;
            Some((&args[0], offset))
        }
        _ => Some((expr, 0)),
    }
}

pub(super) fn storage_offset_base_and_offset(expr: &HirExpr) -> Option<(&HirExpr, ResourceOffset)> {
    match &expr.kind {
        HirExprKind::Intrinsic { name, args, .. }
            if intrinsic_is_address_projection(name) && !args.is_empty() =>
        {
            let offset = args
                .get(1)
                .and_then(non_negative_i32_literal)
                .map(ResourceOffset::Known)
                .unwrap_or(ResourceOffset::Unknown);
            Some((&args[0], offset))
        }
        _ => None,
    }
}

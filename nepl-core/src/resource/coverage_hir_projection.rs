extern crate alloc;

use alloc::string::String;

use crate::hir::{FuncRef, HirExpr, HirExprKind};
use crate::intrinsic_kinds::FieldAccessorKind;
use crate::resource_primitives::MemoryHelperPrimitive;
use crate::runtime_helpers::helper_base_name;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::address_projection::{
    compiler_field_address_base_and_offset, AddressProjectionPrimitive,
};
use super::coverage_hir_projection_aggregate::{
    aggregate_field_exists, aggregate_field_matches_selector, reference_target_type,
};
use super::lower_raw_memory::{raw_memory_op_from_callee, raw_memory_op_from_intrinsic};
use super::model::RawMemoryOp;

pub(super) fn get_field_intrinsic_owner<'a>(
    name: &str,
    args: &'a [HirExpr],
    field_ty: TypeId,
    types: &TypeCtx,
    string_literals: &[String],
) -> Option<&'a HirExpr> {
    if FieldAccessorKind::from_intrinsic_name(helper_base_name(name))
        != Some(FieldAccessorKind::Get)
    {
        return None;
    }
    let owner = args.first()?;
    aggregate_field_matches_selector(types, owner.ty, args.get(1)?, field_ty, string_literals)
        .then_some(owner)
}

pub(super) fn get_field_ref_intrinsic_owner<'a>(
    name: &str,
    args: &'a [HirExpr],
    ref_ty: TypeId,
    types: &TypeCtx,
    string_literals: &[String],
) -> Option<&'a HirExpr> {
    if FieldAccessorKind::from_intrinsic_name(helper_base_name(name))
        != Some(FieldAccessorKind::GetRef)
    {
        return None;
    }
    let owner = args.first()?;
    let owner_ty = reference_target_type(types, owner.ty)?;
    let field_ty = reference_target_type(types, ref_ty)?;
    aggregate_field_matches_selector(types, owner_ty, args.get(1)?, field_ty, string_literals)
        .then_some(owner)
}

pub(super) fn put_field_intrinsic<'a>(
    name: &str,
    args: &'a [HirExpr],
    types: &TypeCtx,
    string_literals: &[String],
) -> Option<(&'a HirExpr, &'a HirExpr)> {
    if FieldAccessorKind::from_intrinsic_name(name) != Some(FieldAccessorKind::Put) {
        return None;
    }
    let [owner, selector, value] = args else {
        return None;
    };
    let base = reference_target_type(types, owner.ty)?;
    aggregate_field_matches_selector(types, base, selector, value.ty, string_literals)
        .then_some((owner, value))
}

pub(super) fn raw_load_address_expr(expr: &HirExpr) -> Option<&HirExpr> {
    match &expr.kind {
        HirExprKind::Intrinsic { name, args, .. }
            if matches!(
                raw_memory_op_from_intrinsic(name),
                Some(RawMemoryOp::Load | RawMemoryOp::LoadU8)
            ) =>
        {
            args.first()
        }
        HirExprKind::Call { callee, args }
            if matches!(
                raw_memory_op_from_callee(callee),
                Some(RawMemoryOp::Load | RawMemoryOp::LoadU8)
            ) =>
        {
            args.first()
        }
        _ => None,
    }
}

pub(super) fn callee_projects_reference_address(
    callee: &FuncRef,
    args: &[HirExpr],
    types: &TypeCtx,
) -> bool {
    projects_reference_address(callee_base_name(callee), args, types)
}

pub(super) fn callee_projects_reference_field(
    callee: &FuncRef,
    args: &[HirExpr],
    ref_ty: TypeId,
    types: &TypeCtx,
) -> bool {
    projects_reference_field(callee_base_name(callee), args, ref_ty, types)
}

pub(super) fn intrinsic_projects_reference_address(
    name: &str,
    args: &[HirExpr],
    types: &TypeCtx,
) -> bool {
    projects_reference_address(Some(helper_base_name(name)), args, types)
}

pub(super) fn intrinsic_projects_reference_field(
    name: &str,
    args: &[HirExpr],
    ref_ty: TypeId,
    types: &TypeCtx,
) -> bool {
    projects_reference_field(Some(helper_base_name(name)), args, ref_ty, types)
}

pub(super) fn compiler_field_load_base_and_offset<'a>(
    name: &str,
    args: &'a [HirExpr],
    field_ty: TypeId,
    types: &TypeCtx,
) -> Option<(&'a HirExpr, usize)> {
    if !matches!(raw_memory_op_from_intrinsic(name), Some(RawMemoryOp::Load)) {
        return None;
    }
    let address = args.first()?;
    let (base, offset) = compiler_field_address_base_and_offset(address)?;
    aggregate_field_exists(types, base.ty, offset, field_ty).then_some((base, offset))
}

fn projects_reference_address(name: Option<&str>, args: &[HirExpr], types: &TypeCtx) -> bool {
    let projects_reference = match name {
        Some(name) if AddressProjectionPrimitive::from_base_name(name).is_some() => true,
        Some(name) => matches!(
            MemoryHelperPrimitive::from_base_name(name),
            Some(
                MemoryHelperPrimitive::RegionPtr
                    | MemoryHelperPrimitive::RegionPtrAt
                    | MemoryHelperPrimitive::RegionTokenRawRef
            )
        ),
        None => false,
    };
    projects_reference
        && args
            .first()
            .is_some_and(|arg| expr_requires_reference_deref_for_projection(types, arg))
}

fn projects_reference_field(
    name: Option<&str>,
    args: &[HirExpr],
    ref_ty: TypeId,
    types: &TypeCtx,
) -> bool {
    if name.and_then(AddressProjectionPrimitive::from_base_name)
        != Some(AddressProjectionPrimitive::Add)
        || args.len() != 2
    {
        return false;
    }
    let Some(owner) = args.first() else {
        return false;
    };
    let Some(owner_ty) = reference_target_type(types, owner.ty) else {
        return false;
    };
    let Some(field_ty) = reference_target_type(types, ref_ty) else {
        return false;
    };
    let HirExprKind::LiteralI32(offset) = args[1].kind else {
        return false;
    };
    if offset < 0 {
        return false;
    }
    aggregate_field_exists(types, owner_ty, offset as usize, field_ty)
}

fn callee_base_name(callee: &FuncRef) -> Option<&str> {
    match callee {
        FuncRef::Builtin(name) | FuncRef::User(name, _, _) => Some(helper_base_name(name)),
        FuncRef::Trait { .. } => None,
    }
}

fn expr_is_reference(types: &TypeCtx, ty: TypeId) -> bool {
    matches!(
        types.get_ref(types.resolve_named_type_id(types.resolve_id(ty))),
        TypeKind::Reference(_, _)
    )
}

pub(super) fn expr_requires_reference_deref_for_projection(
    types: &TypeCtx,
    expr: &HirExpr,
) -> bool {
    expr_is_reference(types, expr.ty) && !expr_is_addr_of_value(expr)
}

fn expr_is_addr_of_value(expr: &HirExpr) -> bool {
    match &expr.kind {
        HirExprKind::AddrOf(_) => true,
        HirExprKind::Block(block) => {
            block
                .lines
                .iter()
                .any(|line| expr_is_addr_of_value(&line.expr))
                || block
                    .lines
                    .iter()
                    .rev()
                    .find(|line| !line.drop_result)
                    .is_some_and(|line| expr_is_addr_of_value(&line.expr))
        }
        _ => false,
    }
}

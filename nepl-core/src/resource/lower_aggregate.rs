extern crate alloc;

use alloc::vec::Vec;

use crate::hir::{HirExpr, HirExprKind};
use crate::intrinsic_kinds::FieldAccessorKind;
use crate::runtime_helpers::helper_base_name;
use crate::types::TypeId;

use super::address_projection::{
    compiler_field_address_base_and_offset, non_negative_i32_literal, AddressProjectionPrimitive,
};
use super::lower::{
    lower_expr_skeleton, place_from_expr_skeleton, LoweringContext, LoweringEnvironment,
};
use super::lower_aggregate_projection::{
    aggregate_field_projection, aggregate_field_projection_by_selector, reference_target_type,
};
use super::lower_raw_memory::raw_memory_op_from_intrinsic;
use super::model::{Place, PlaceProjection, RawMemoryOp, ResourceExprKind, ResourceOp};
use super::place_utils::raw_memory_cell_place;

/// 構造体とタプルの射影を一つの場所として求める。途中の所有者を値として
/// 読み出すと、末端が Copy の場合もその所有者全体が移動する。
pub(super) fn lower_field_source(
    expr: &HirExpr,
    ops: &mut Vec<ResourceOp>,
    ctx: &mut LoweringContext,
    env: &LoweringEnvironment,
) -> Option<(Place, ResourceExprKind)> {
    let HirExprKind::Intrinsic { name, args, .. } = &expr.kind else {
        return None;
    };
    let (owner, projection, kind) = if FieldAccessorKind::from_intrinsic_name(helper_base_name(name))
        == Some(FieldAccessorKind::Get)
    {
        let owner = args.first()?;
        let projection = aggregate_field_projection_by_selector(
            env.types,
            owner.ty,
            args.get(1)?,
            expr.ty,
            env.string_literals,
        )?;
        (owner, projection, ResourceExprKind::Borrow)
    } else {
        if raw_memory_op_from_intrinsic(name) != Some(RawMemoryOp::Load) {
            return None;
        }
        let (owner, offset) =
            compiler_field_address_base_and_offset(args.first()?, env.scalars, env.types)?;
        let projection = aggregate_field_projection(env.types, owner.ty, offset, expr.ty)?;
        (owner, projection, ResourceExprKind::Intrinsic)
    };

    // コンパイラが生成するフィールド取得も load を用いる。型付きの射影を
    // 先に確定し、生のメモリから集成体を取得するときだけセルを起点とする。
    let base = if let Some((place, _)) = lower_field_source(owner, ops, ctx, env) {
        place
    } else if let Some(address) = env.callee_effects.load_address(owner) {
        let address = lower_place_operand(address, ops, ctx, env);
        raw_memory_cell_place(&address, owner.ty)
    } else {
        lower_non_field_place(owner, ops, ctx, env)
    };
    Some((base.with_projection(projection, expr.ty), kind))
}

/// 借用や間接参照の対象に対しても、値の読み出しを介さずに位置を求める。
pub(super) fn lower_place_operand(
    expr: &HirExpr,
    ops: &mut Vec<ResourceOp>,
    ctx: &mut LoweringContext,
    env: &LoweringEnvironment,
) -> Place {
    if let Some((place, _)) = lower_field_source(expr, ops, ctx, env) {
        return place;
    }
    lower_non_field_place(expr, ops, ctx, env)
}

fn lower_non_field_place(
    expr: &HirExpr,
    ops: &mut Vec<ResourceOp>,
    ctx: &mut LoweringContext,
    env: &LoweringEnvironment,
) -> Place {
    if let HirExprKind::Deref(inner) = &expr.kind {
        return lower_place_operand(inner, ops, ctx, env)
            .with_projection(PlaceProjection::Deref, expr.ty);
    }
    let place = place_from_expr_skeleton(expr, ctx);
    if matches!(&place.root, super::model::PlaceRoot::Unknown) {
        lower_expr_skeleton(expr, ops, ctx, env)
    } else {
        place
    }
}

pub(super) fn lower_get_field_ref_intrinsic_source(
    name: &str,
    args: &[HirExpr],
    ref_ty: TypeId,
    ops: &mut Vec<ResourceOp>,
    ctx: &mut LoweringContext,
    env: &LoweringEnvironment,
) -> Option<Place> {
    if FieldAccessorKind::from_intrinsic_name(helper_base_name(name))
        != Some(FieldAccessorKind::GetRef)
    {
        return None;
    }
    let field_ty = reference_target_type(env.types, ref_ty)?;
    referenced_field_place(args, field_ty, ops, ctx, env)
}

pub(super) fn lower_put_field_target(
    name: &str,
    args: &[HirExpr],
    ops: &mut Vec<ResourceOp>,
    ctx: &mut LoweringContext,
    env: &LoweringEnvironment,
) -> Option<Place> {
    if FieldAccessorKind::from_intrinsic_name(name) != Some(FieldAccessorKind::Put) {
        return None;
    }
    referenced_field_place(args, args.get(2)?.ty, ops, ctx, env)
}

pub(super) fn lower_reference_address_projection_source(
    name: &str,
    args: &[HirExpr],
    ref_ty: TypeId,
    ops: &mut Vec<ResourceOp>,
    ctx: &mut LoweringContext,
    env: &LoweringEnvironment,
) -> Option<Place> {
    if AddressProjectionPrimitive::from_intrinsic(name) != Some(AddressProjectionPrimitive::Add)
        || args.len() != 2
    {
        return None;
    }
    let owner = args.first()?;
    let owner_ty = reference_target_type(env.types, owner.ty)?;
    let field_ty = reference_target_type(env.types, ref_ty)?;
    let offset_bytes = non_negative_i32_literal(args.get(1)?)?;
    let projection = aggregate_field_projection(env.types, owner_ty, offset_bytes, field_ty)?;
    let base = reference_owner_target_place(owner, owner_ty, ops, ctx, env);
    Some(base.with_projection(projection, field_ty))
}

fn referenced_field_place(
    args: &[HirExpr],
    field_ty: TypeId,
    ops: &mut Vec<ResourceOp>,
    ctx: &mut LoweringContext,
    env: &LoweringEnvironment,
) -> Option<Place> {
    let owner = args.first()?;
    let owner_ref_target = reference_target_type(env.types, owner.ty);
    let owner_ty = owner_ref_target.unwrap_or(owner.ty);
    let selector = args.get(1)?;
    let Some(projection) = aggregate_field_projection_by_selector(
        env.types,
        owner_ty,
        selector,
        field_ty,
        env.string_literals,
    ) else {
        return None;
    };
    let base = if owner_ref_target.is_some() {
        reference_owner_target_place(owner, owner_ty, ops, ctx, env)
    } else {
        lower_place_operand(owner, ops, ctx, env)
    };
    Some(base.with_projection(projection, field_ty))
}

fn reference_owner_target_place(
    owner: &HirExpr,
    target_ty: TypeId,
    ops: &mut Vec<ResourceOp>,
    ctx: &mut LoweringContext,
    env: &LoweringEnvironment,
) -> Place {
    if let HirExprKind::AddrOf(inner) = &owner.kind {
        return lower_place_operand(inner, ops, ctx, env);
    }
    lower_place_operand(owner, ops, ctx, env).with_projection(PlaceProjection::Deref, target_ty)
}

use alloc::vec::Vec;

use crate::hir::{HirExpr, HirExprKind};
use crate::resource_primitives::{type_is_raw_pointer, MemoryHelperPrimitive};
use crate::span::Span;
use crate::types::TypeId;

use super::compiler_memory_place::{mem_ptr_raw_field_place, region_token_raw_field_place};
use super::lower::LoweringEnvironment;
use super::lower_layout_intrinsic::{layout_expr_from_callee, layout_intrinsic_i32_value};
use super::lower_raw_address_offset::RawAddressOffset;
use super::lower_raw_address_place::{
    raw_address_alias_target, raw_address_place_from_actual_argument, reference_target_type,
    region_token_place_from_actual_arg,
};
pub(super) use super::lower_raw_address_return::push_transparent_raw_address_return_projection;
use super::lower_raw_address_source::{push_raw_address_op, RawAddressSource};
use super::model::{
    Place, PlaceProjection, RawAddressAliasKind, RawAddressViewKind, ResourceExprKind, ResourceOffset,
    ResourceOp, StorageOrigin,
};
use super::place_utils::reference_target_place;
use super::result_variant::ResultVariant;
use super::scalar_primitive::I32ArithmeticPrimitive;

pub(super) fn push_core_mem_wrapper_semantics(
    memory: Option<MemoryHelperPrimitive>,
    hir_args: &[HirExpr],
    arg_places: &[Place],
    output: &Place,
    ops: &mut Vec<ResourceOp>,
    env: &LoweringEnvironment,
    span: Span,
) -> bool {
    match memory {
        Some(MemoryHelperPrimitive::MemPtrWrap) => {
            let Some(raw) = arg_places.first() else {
                return false;
            };
            ops.push(ResourceOp::RawAddressAlias {
                source: raw.clone(),
                target: mem_ptr_raw_field_place(env.types, output, env.types.i32()),
                kind: RawAddressAliasKind::InternalHelper,
                span,
            });
            true
        }
        Some(MemoryHelperPrimitive::MemPtrAddr) => {
            let (Some(arg), Some(ptr)) = (hir_args.first(), arg_places.first()) else {
                return false;
            };
            let target_ty = reference_target_type(env.types, ptr.ty).unwrap_or(ptr.ty);
            if !type_is_raw_pointer(env.types, target_ty)
                || env.types.resolve_id(output.ty) != env.types.i32()
            {
                return false;
            }
            push_raw_address_op(
                raw_address_place_from_actual_argument(arg, ptr, env),
                output.clone(),
                Some(RawAddressViewKind::InternalHelper),
                ops,
                span,
            );
            true
        }
        Some(MemoryHelperPrimitive::MemPtrAdd) => {
            let Some(ptr) = arg_places.first() else {
                return false;
            };
            if !type_is_raw_pointer(env.types, ptr.ty) {
                return false;
            }
            let mut raw = mem_ptr_raw_field_place(env.types, ptr, env.types.i32());
            let view_kind = Some(RawAddressViewKind::MemPtrOffset);
            raw = raw_address_place_with_offset(
                raw,
                raw_address_offset_from_actual_arg(1, hir_args, arg_places, env),
                env.types.i32(),
            );
            push_raw_address_op(
                raw,
                mem_ptr_raw_field_place(env.types, output, env.types.i32()),
                view_kind,
                ops,
                span,
            );
            true
        }
        Some(MemoryHelperPrimitive::RegionNew) => {
            let Some(raw) = arg_places.first() else {
                return false;
            };
            let target = region_token_raw_field_place(env.types, output, env.types.i32());
            ops.push(ResourceOp::RawAddressAlias {
                source: raw.clone(),
                target,
                kind: RawAddressAliasKind::OwnerTokenConstruct,
                span,
            });
            true
        }
        Some(MemoryHelperPrimitive::RegionPtr) => {
            let Some(source) =
                region_token_raw_source_from_actual_arg(0, hir_args, arg_places, env)
            else {
                return false;
            };
            let source = source.into_place_and_view(env.types.i32());
            push_raw_address_op(
                source.place,
                mem_ptr_raw_field_place(env.types, output, env.types.i32()),
                Some(RawAddressViewKind::NonOwningProjection),
                ops,
                span,
            );
            true
        }
        Some(MemoryHelperPrimitive::RegionPtrAt) => {
            let Some(source) =
                region_token_raw_source_from_actual_arg(0, hir_args, arg_places, env)
            else {
                return false;
            };
            let source = source
                .with_added_offset(raw_address_offset_from_actual_arg(
                    1, hir_args, arg_places, env,
                ))
                .into_non_owning_view()
                .into_place_and_view(env.types.i32());
            let Some(ok_payload) = ResultVariant::Ok.payload_place(env.types, output) else {
                return false;
            };
            push_raw_address_op(
                source.place,
                mem_ptr_raw_field_place(env.types, &ok_payload, env.types.i32()),
                source.view_kind,
                ops,
                span,
            );
            true
        }
        Some(MemoryHelperPrimitive::RegionTokenRawRef) => {
            let Some(source) =
                region_token_raw_source_from_actual_arg(0, hir_args, arg_places, env)
            else {
                return false;
            };
            let Some(target_ty) = reference_target_type(env.types, output.ty) else {
                return false;
            };
            push_raw_address_op(
                source.base,
                reference_target_place(output, target_ty),
                Some(RawAddressViewKind::InternalHelper),
                ops,
                span,
            );
            true
        }
        _ => false,
    }
}

pub(super) fn push_core_mem_owner_storage_origin(
    memory: Option<MemoryHelperPrimitive>,
    output: &Place,
    ops: &mut Vec<ResourceOp>,
    env: &LoweringEnvironment,
    span: Span,
) {
    if memory != Some(MemoryHelperPrimitive::RegionNew) {
        return;
    }
    ops.push(ResourceOp::StorageOrigin {
        target: region_token_raw_field_place(env.types, output, env.types.i32()),
        origin: StorageOrigin::Owned,
        span,
    });
}

pub(super) fn push_named_raw_address_semantics(
    memory: Option<MemoryHelperPrimitive>,
    arithmetic: Option<I32ArithmeticPrimitive>,
    hir_args: &[HirExpr],
    arg_places: &[Place],
    output: &Place,
    ops: &mut Vec<ResourceOp>,
    env: &LoweringEnvironment,
    span: Span,
) {
    let Some(source) =
        raw_address_source_from_actual_named_expr(memory, arithmetic, hir_args, arg_places, env)
    else {
        return;
    };
    let source = source.into_place_and_view(env.types.i32());
    push_raw_address_op(
        source.place,
        raw_address_alias_target(output, env),
        source.view_kind,
        ops,
        span,
    );
}

pub(super) fn i32_const_from_actual_arg(expr: &HirExpr, env: &LoweringEnvironment) -> Option<i32> {
    i32_const_from_expr(expr, env, &|_| None)
}

/// 各演算で下位 32 ビットを取り、評価後の値をアドレスの変位に用いる。
/// 戻り式の仮引数だけを呼び出し側の定数に置き換える。
pub(super) fn i32_const_from_expr(
    expr: &HirExpr,
    env: &LoweringEnvironment,
    parameter: &impl Fn(&str) -> Option<i32>,
) -> Option<i32> {
    let (op, args) = match &expr.kind {
        HirExprKind::LiteralI32(value) => return Some(*value),
        HirExprKind::Var(name) => return parameter(name),
        HirExprKind::Call { callee, args } => {
            let Some(op) = env.scalars.arithmetic(callee, args, expr.ty, env.types) else {
                return match layout_expr_from_callee(callee, env)? {
                    ResourceExprKind::LiteralI32(value) => Some(value),
                    _ => None,
                };
            };
            (op, args)
        }
        HirExprKind::Intrinsic {
            name,
            type_args,
            args,
        } => {
            if let Some(value) = layout_intrinsic_i32_value(name, type_args, env) {
                return Some(value);
            }
            (I32ArithmeticPrimitive::from_codegen_intrinsic_name(name)?, args)
        }
        _ => return None,
    };
    let [left, right] = args.as_slice() else { return None };
    let value = |arg| i32_const_from_expr(arg, env, parameter);
    match (op, value(left)) {
        (I32ArithmeticPrimitive::Mul, Some(0)) => Some(0),
        (I32ArithmeticPrimitive::Mul, None) => (value(right) == Some(0)).then_some(0),
        (_, left) => Some(op.wrapping_i32(left?, value(right)?)),
    }
}

fn raw_address_source_from_actual_named_expr(
    memory: Option<MemoryHelperPrimitive>,
    arithmetic: Option<I32ArithmeticPrimitive>,
    args: &[HirExpr],
    arg_places: &[Place],
    env: &LoweringEnvironment,
) -> Option<RawAddressSource> {
    if memory == Some(MemoryHelperPrimitive::StrAddr) && args.len() == 1 && arg_places.len() == 1 {
        return raw_address_source_from_actual_arg(0, args, arg_places, env)
            .map(RawAddressSource::into_internal_view);
    }
    match arithmetic {
        Some(I32ArithmeticPrimitive::Add) if args.len() == 2 && arg_places.len() == 2 => {
            if i32_const_from_actual_arg(&args[0], env).is_some()
                && i32_const_from_actual_arg(&args[1], env).is_none()
            {
                raw_address_source_from_actual_arg(1, args, arg_places, env).map(|source| {
                    source.with_added_offset(raw_address_offset_from_actual_arg(
                        0, args, arg_places, env,
                    ))
                })
            } else {
                raw_address_source_from_actual_arg(0, args, arg_places, env).map(|source| {
                    source.with_added_offset(raw_address_offset_from_actual_arg(
                        1, args, arg_places, env,
                    ))
                })
            }
        }
        Some(I32ArithmeticPrimitive::Sub) if args.len() == 2 && arg_places.len() == 2 => {
            raw_address_source_from_actual_arg(0, args, arg_places, env).map(|source| {
                source.with_subtracted_offset(raw_address_offset_from_actual_arg(
                    1, args, arg_places, env,
                ))
            })
        }
        _ => None,
    }
}

pub(super) fn raw_address_offset_from_actual_arg(
    index: usize,
    args: &[HirExpr],
    arg_places: &[Place],
    env: &LoweringEnvironment,
) -> RawAddressOffset {
    if let Some(value) = args
        .get(index)
        .and_then(|arg| i32_const_from_actual_arg(arg, env))
    {
        return RawAddressOffset::Known(i64::from(value));
    }
    arg_places
        .get(index)
        .map(RawAddressOffset::symbolic)
        .unwrap_or(RawAddressOffset::Unknown)
}

fn raw_address_place_with_offset(raw: Place, offset: RawAddressOffset, raw_ty: TypeId) -> Place {
    match offset {
        RawAddressOffset::Known(0) => raw,
        RawAddressOffset::Known(bytes) if bytes > 0 => match usize::try_from(bytes) {
            Ok(bytes) => raw.with_projection(
                PlaceProjection::StorageOffset(ResourceOffset::Known(bytes)),
                raw_ty,
            ),
            Err(_) => raw.with_projection(
                PlaceProjection::StorageOffset(ResourceOffset::Unknown),
                raw_ty,
            ),
        },
        RawAddressOffset::Symbolic { place } => raw.with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Symbolic { place }),
            raw_ty,
        ),
        RawAddressOffset::SymbolicPlusKnown { place, bytes } => {
            let raw = raw.with_projection(
                PlaceProjection::StorageOffset(ResourceOffset::Symbolic { place }),
                raw_ty,
            );
            match usize::try_from(bytes) {
                Ok(bytes) => raw.with_projection(
                    PlaceProjection::StorageOffset(ResourceOffset::Known(bytes)),
                    raw_ty,
                ),
                Err(_) => raw.with_projection(
                    PlaceProjection::StorageOffset(ResourceOffset::Unknown),
                    raw_ty,
                ),
            }
        }
        RawAddressOffset::Known(_) | RawAddressOffset::Unknown => raw.with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Unknown),
            raw_ty,
        ),
    }
}

pub(super) fn raw_address_source_from_actual_arg(
    index: usize,
    args: &[HirExpr],
    arg_places: &[Place],
    env: &LoweringEnvironment,
) -> Option<RawAddressSource> {
    Some(RawAddressSource {
        base: raw_address_place_from_actual_argument(args.get(index)?, arg_places.get(index)?, env),
        offset: RawAddressOffset::Known(0),
        explicit_offset: false,
        non_owning_view: false,
        internal_view: false,
    })
}

fn region_token_raw_source_from_actual_arg(
    index: usize,
    args: &[HirExpr],
    arg_places: &[Place],
    env: &LoweringEnvironment,
) -> Option<RawAddressSource> {
    let token = region_token_place_from_actual_arg(args.get(index)?, arg_places.get(index)?, env)?;
    Some(RawAddressSource {
        base: region_token_raw_field_place(env.types, &token, env.types.i32()),
        offset: RawAddressOffset::Known(0),
        explicit_offset: false,
        non_owning_view: false,
        internal_view: false,
    })
}

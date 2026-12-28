extern crate alloc;

use alloc::vec::Vec;

use crate::hir::{FuncRef, HirBody, HirExpr, HirExprKind, HirFunction};
use crate::intrinsic_kinds::FieldAccessorKind;
use crate::resource_primitives::{
    type_is_owner_token, type_is_raw_pointer, CompilerMemoryFieldSpec, MemoryHelperPrimitive,
};
use crate::runtime_helpers::helper_base_name;
use crate::span::Span;
use crate::types::{TypeId, TypeKind};

use super::compiler_memory_place::region_token_raw_field_place;
use super::lower::LoweringEnvironment;
use super::lower_call::func_ref_base_name;
use super::lower_raw_address_offset::RawAddressOffset;
use super::lower_raw_address_place::{
    raw_address_alias_target, raw_address_place_from_actual_argument,
    region_token_place_from_actual_arg,
};
use super::lower_raw_address_return_util::{
    function_param_index, i32_const_from_return_expr, literal_field_name,
    raw_address_offset_from_return_expr,
};
use super::lower_raw_address_source::{push_raw_address_op, RawAddressSource};
use super::memory_definition::intrinsic_memory_helper;
use super::model::{Place, ResourceOp};
use super::scalar_primitive::I32ArithmeticPrimitive;

const TRANSPARENT_RAW_ADDRESS_RETURN_DEPTH_LIMIT: usize = 8;

pub(super) fn push_transparent_raw_address_return_projection(
    callee: &FuncRef,
    hir_args: &[HirExpr],
    arg_places: &[Place],
    output: &Place,
    ops: &mut Vec<ResourceOp>,
    env: &LoweringEnvironment,
    span: Span,
) {
    if env.memory.operation(callee, hir_args, output.ty, env.types)
        .is_some_and(MemoryHelperPrimitive::has_dedicated_raw_address_lowering)
    {
        return;
    }
    let Some(function) = env.function(callee) else {
        return;
    };
    if function.params.len() != hir_args.len() || hir_args.len() != arg_places.len() {
        return;
    }
    if !raw_address_output_can_carry_value(env, output.ty) {
        return;
    }
    if matches!(env.types.get_ref(env.types.resolve_id(output.ty)), TypeKind::I32) {
        if let Some(source) = super::lower_raw_selection::selected_raw_argument(
            function, hir_args, arg_places, env,
        ) {
            push_raw_address_op(source, output.clone(), None, ops, span);
            return;
        }
    }
    let Some(return_expr) = function_return_expr(function) else {
        return;
    };
    let Some(source) = raw_address_source_from_return_expr(
        return_expr,
        function,
        hir_args,
        arg_places,
        env,
        RawAddressReturnContext::DirectReturn,
        0,
    ) else {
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

fn function_return_expr(function: &HirFunction) -> Option<&HirExpr> {
    let HirBody::Block(block) = &function.body else {
        return None;
    };
    block
        .lines
        .iter()
        .rev()
        .find(|line| !line.drop_result)
        .map(|line| &line.expr)
}

fn raw_address_source_from_return_expr(
    expr: &HirExpr,
    function: &HirFunction,
    hir_args: &[HirExpr],
    arg_places: &[Place],
    env: &LoweringEnvironment,
    context: RawAddressReturnContext,
    depth: usize,
) -> Option<RawAddressSource> {
    match &expr.kind {
        HirExprKind::Var(name) => {
            let index = function_param_index(function, name)?;
            let hir_arg = hir_args.get(index)?;
            let arg_place = arg_places.get(index)?;
            let base = raw_address_place_from_actual_argument(hir_arg, arg_place, env);
            if matches!(context, RawAddressReturnContext::DirectReturn) && base == *arg_place {
                return None;
            }
            Some(RawAddressSource {
                base,
                offset: RawAddressOffset::Known(0),
                explicit_offset: false,
                non_owning_view: false,
                internal_view: false,
            })
        }
        HirExprKind::Call { callee, args } => raw_address_source_from_return_named_call(
            callee,
            args,
            expr.ty,
            RawAddressReturnCalleeEvidence::OrdinaryCall,
            function,
            hir_args,
            arg_places,
            env,
            context,
            depth,
        ),
        HirExprKind::Intrinsic { name, args, .. } => raw_address_source_from_return_named_call(
            &FuncRef::Builtin(name.clone()),
            args,
            expr.ty,
            RawAddressReturnCalleeEvidence::Intrinsic,
            function,
            hir_args,
            arg_places,
            env,
            context,
            depth,
        ),
        HirExprKind::StructConstruct { fields, .. } if type_is_raw_pointer(env.types, expr.ty) => {
            raw_address_source_from_return_expr(
                fields.first()?,
                function,
                hir_args,
                arg_places,
                env,
                RawAddressReturnContext::AddressOperand,
                depth,
            )
        }
        HirExprKind::Deref(inner) => raw_address_source_from_return_expr(
            inner, function, hir_args, arg_places, env, context, depth,
        ),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RawAddressReturnContext {
    DirectReturn,
    AddressOperand,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RawAddressReturnCalleeEvidence {
    OrdinaryCall,
    Intrinsic,
}

impl RawAddressReturnCalleeEvidence {
    fn field_accessor_kind(self, name: &str) -> Option<FieldAccessorKind> {
        match self {
            Self::OrdinaryCall => None,
            Self::Intrinsic => FieldAccessorKind::from_intrinsic_name(helper_base_name(name)),
        }
    }
}

fn raw_address_source_from_return_operand_expr(
    expr: &HirExpr,
    function: &HirFunction,
    hir_args: &[HirExpr],
    arg_places: &[Place],
    env: &LoweringEnvironment,
) -> Option<RawAddressSource> {
    raw_address_source_from_return_expr(
        expr,
        function,
        hir_args,
        arg_places,
        env,
        RawAddressReturnContext::AddressOperand,
        0,
    )
}

fn raw_address_source_from_return_named_call(
    callee: &FuncRef,
    args: &[HirExpr],
    return_ty: TypeId,
    callee_evidence: RawAddressReturnCalleeEvidence,
    function: &HirFunction,
    hir_args: &[HirExpr],
    arg_places: &[Place],
    env: &LoweringEnvironment,
    context: RawAddressReturnContext,
    depth: usize,
) -> Option<RawAddressSource> {
    let name = func_ref_base_name(callee)?;
    let memory = match callee_evidence {
        RawAddressReturnCalleeEvidence::OrdinaryCall => {
            env.memory.operation(callee, args, return_ty, env.types)
        }
        RawAddressReturnCalleeEvidence::Intrinsic => intrinsic_memory_helper(name),
    };
    match memory {
        Some(MemoryHelperPrimitive::MemPtrAddr) if args.len() == 1 => {
            return raw_address_source_from_return_operand_expr(
                &args[0], function, hir_args, arg_places, env,
            )
            .map(RawAddressSource::into_non_owning_view);
        }
        Some(MemoryHelperPrimitive::MemPtrWrap | MemoryHelperPrimitive::StrFromAddrUnchecked)
            if args.len() == 1 =>
        {
            return raw_address_source_from_return_operand_expr(
                &args[0], function, hir_args, arg_places, env,
            );
        }
        Some(MemoryHelperPrimitive::StrAddr) if args.len() == 1 => {
            return raw_address_source_from_return_operand_expr(
                &args[0], function, hir_args, arg_places, env,
            )
            .map(RawAddressSource::into_non_owning_view);
        }
        Some(MemoryHelperPrimitive::MemPtrAdd) if args.len() >= 2 => {
            return raw_address_source_from_return_operand_expr(
                &args[0], function, hir_args, arg_places, env,
            )
            .map(|source| {
                source.with_added_offset(raw_address_offset_from_return_expr(
                    &args[1], function, hir_args, arg_places, env,
                ))
            });
        }
        Some(MemoryHelperPrimitive::RegionNew) if args.len() >= 2 => {
            return raw_address_source_from_return_operand_expr(
                &args[0], function, hir_args, arg_places, env,
            );
        }
        Some(MemoryHelperPrimitive::RegionPtr) if args.len() == 1 => {
            return raw_address_source_from_region_token_raw_expr(
                &args[0], function, hir_args, arg_places, env,
            )
            .map(RawAddressSource::into_non_owning_view);
        }
        Some(MemoryHelperPrimitive::RegionTokenRawRef) if args.len() == 1 => {
            return raw_address_source_from_region_token_raw_expr(
                &args[0], function, hir_args, arg_places, env,
            );
        }
        _ => {}
    }
    let arithmetic = match (callee_evidence, callee) {
        (RawAddressReturnCalleeEvidence::Intrinsic, FuncRef::Builtin(intrinsic)) => {
            I32ArithmeticPrimitive::from_codegen_intrinsic_name(intrinsic)
        }
        (RawAddressReturnCalleeEvidence::Intrinsic, _) => None,
        (RawAddressReturnCalleeEvidence::OrdinaryCall, _) => {
            env.scalars.arithmetic(callee, args, return_ty, env.types)
        }
    };
    if let Some(source) = raw_address_source_from_return_arithmetic_expr(
        arithmetic, args, function, hir_args, arg_places, env,
    ) {
        return Some(source);
    }
    let field_accessor = callee_evidence.field_accessor_kind(name);
    if field_accessor == Some(FieldAccessorKind::Get)
        && args.len() >= 2
        && literal_field_name(env, &args[1]) == Some(CompilerMemoryFieldSpec::RawI32.name())
        && type_is_raw_pointer(env.types, args[0].ty)
    {
        return raw_address_source_from_return_operand_expr(
            &args[0], function, hir_args, arg_places, env,
        );
    }
    if field_accessor == Some(FieldAccessorKind::Get)
        && args.len() >= 2
        && type_is_owner_token(env.types, args[0].ty)
        && matches!(
            env.types.get_ref(
                env.types
                    .resolve_named_type_id(env.types.resolve_id(return_ty))
            ),
            TypeKind::I32
        )
        && literal_field_name(env, &args[1])
            .is_none_or(|field_name| field_name == CompilerMemoryFieldSpec::RawI32.name())
    {
        return raw_address_source_from_region_token_raw_expr(
            &args[0], function, hir_args, arg_places, env,
        );
    }
    raw_address_source_from_transparent_user_call(
        callee, args, function, hir_args, arg_places, env, context, depth,
    )
}

fn raw_address_source_from_transparent_user_call(
    callee: &FuncRef,
    args: &[HirExpr],
    function: &HirFunction,
    hir_args: &[HirExpr],
    arg_places: &[Place],
    env: &LoweringEnvironment,
    context: RawAddressReturnContext,
    depth: usize,
) -> Option<RawAddressSource> {
    if depth >= TRANSPARENT_RAW_ADDRESS_RETURN_DEPTH_LIMIT {
        return None;
    }
    let callee_function = env.function(callee)?;
    if callee_function.params.len() != args.len() {
        return None;
    }
    let return_expr = function_return_expr(callee_function)?;
    let mapped_arg_places = args
        .iter()
        .map(|arg| transparent_actual_arg_place(arg, function, hir_args, arg_places, env))
        .collect::<Option<Vec<_>>>()?;
    raw_address_source_from_return_expr(
        return_expr,
        callee_function,
        args,
        &mapped_arg_places,
        env,
        context,
        depth + 1,
    )
}

fn transparent_actual_arg_place(
    expr: &HirExpr,
    function: &HirFunction,
    hir_args: &[HirExpr],
    arg_places: &[Place],
    env: &LoweringEnvironment,
) -> Option<Place> {
    match &expr.kind {
        HirExprKind::Var(name) => function_param_index(function, name)
            .and_then(|index| arg_places.get(index).cloned())
            .or_else(|| Some(Place::local(name.clone(), expr.ty))),
        HirExprKind::Deref(inner) => {
            let projection_ty = deref_projection_type(env, inner.ty, expr.ty);
            transparent_actual_arg_place(inner, function, hir_args, arg_places, env).map(|place| {
                place.with_projection(super::model::PlaceProjection::Deref, projection_ty)
            })
        }
        HirExprKind::AddrOf(inner) => {
            transparent_actual_arg_place(inner, function, hir_args, arg_places, env)
        }
        _ => hir_args
            .iter()
            .position(|arg| core::ptr::eq(arg, expr))
            .and_then(|index| arg_places.get(index).cloned()),
    }
}

fn deref_projection_type(
    env: &LoweringEnvironment,
    reference_ty: TypeId,
    fallback_ty: TypeId,
) -> TypeId {
    let resolved = env
        .types
        .resolve_named_type_id(env.types.resolve_id(reference_ty));
    match env.types.get_ref(resolved) {
        TypeKind::Reference(target, _) => *target,
        _ => fallback_ty,
    }
}

fn raw_address_source_from_return_arithmetic_expr(
    arithmetic: Option<I32ArithmeticPrimitive>,
    args: &[HirExpr],
    function: &HirFunction,
    hir_args: &[HirExpr],
    arg_places: &[Place],
    env: &LoweringEnvironment,
) -> Option<RawAddressSource> {
    match arithmetic {
        Some(I32ArithmeticPrimitive::Add) if args.len() == 2 => {
            let left = i32_const_from_return_expr(&args[0], function, hir_args, env);
            let constant_first = || {
                let offset = RawAddressOffset::Known(i64::from(left?));
                raw_address_source_from_return_operand_expr(
                    &args[1], function, hir_args, arg_places, env,
                )
                .map(|source| source.with_added_offset(offset))
            };
            // 左辺が仮引数を含む定数式でも、右辺のアドレスを基点とする。
            if left.is_some() && i32_const_from_return_expr(&args[1], function, hir_args, env).is_none() {
                return constant_first();
            }
            raw_address_source_from_return_operand_expr(
                &args[0], function, hir_args, arg_places, env,
            )
            .map(|source| {
                source.with_added_offset(raw_address_offset_from_return_expr(
                    &args[1], function, hir_args, arg_places, env,
                ))
            })
            .or_else(constant_first)
        }
        Some(I32ArithmeticPrimitive::Sub) if args.len() == 2 => {
            raw_address_source_from_return_operand_expr(
                &args[0], function, hir_args, arg_places, env,
            )
            .map(|source| {
                source.with_subtracted_offset(raw_address_offset_from_return_expr(
                    &args[1], function, hir_args, arg_places, env,
                ))
            })
        }
        _ => None,
    }
}

fn raw_address_source_from_region_token_raw_expr(
    expr: &HirExpr,
    function: &HirFunction,
    hir_args: &[HirExpr],
    arg_places: &[Place],
    env: &LoweringEnvironment,
) -> Option<RawAddressSource> {
    match &expr.kind {
        HirExprKind::Var(name) => {
            let index = function_param_index(function, name)?;
            let token = region_token_place_from_actual_arg(
                hir_args.get(index)?,
                arg_places.get(index)?,
                env,
            )?;
            Some(RawAddressSource {
                base: region_token_raw_field_place(env.types, &token, env.types.i32()),
                offset: RawAddressOffset::Known(0),
                explicit_offset: false,
                non_owning_view: false,
                internal_view: false,
            })
        }
        HirExprKind::Call { callee, args }
            if env.memory.operation(callee, args, expr.ty, env.types)
                == Some(MemoryHelperPrimitive::RegionNew) =>
        {
            raw_address_source_from_return_operand_expr(
                args.first()?,
                function,
                hir_args,
                arg_places,
                env,
            )
        }
        _ => None,
    }
}

fn raw_address_output_can_carry_value(env: &LoweringEnvironment, ty: TypeId) -> bool {
    let resolved = env.types.resolve_named_type_id(env.types.resolve_id(ty));
    if matches!(env.types.get_ref(resolved), TypeKind::Reference(_, _)) {
        return false;
    }
    matches!(env.types.get_ref(resolved), TypeKind::I32 | TypeKind::Str)
        || type_is_raw_pointer(env.types, ty)
        || type_is_owner_token(env.types, ty)
}

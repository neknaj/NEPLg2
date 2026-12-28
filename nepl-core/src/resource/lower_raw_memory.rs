extern crate alloc;

use alloc::collections::BTreeMap;

use crate::effects::{
    raw_callee_internal_effect, raw_memory_intrinsic_op_from_name, raw_memory_op_from_name,
    raw_operation_effect, InternalEffect,
};
use crate::hir::{FuncRef, HirExpr, HirExprKind, HirModule};
use crate::resource_primitives::type_is_raw_pointer;
use crate::types::TypeCtx;

use super::empty_transfer::empty_transfer_returns_without_access;
use super::lower::LoweringEnvironment;
use super::model::{Place, RawMemoryOp};

/// 定義で確定した操作を、単相化後の関数名と外部関数の局所名から参照する。
/// 通常の関数は宣言した effect を用いるため、この表には登録しない。
pub(super) struct CalleeEffects<'a>(BTreeMap<&'a str, InternalEffect>);

impl<'a> CalleeEffects<'a> {
    pub(super) fn new(module: &'a HirModule) -> Self {
        let mut effects = BTreeMap::new();
        for function in &module.functions {
            if let Some(op) = function.raw_memory_op {
                effects.insert(function.name.as_str(), raw_operation_effect(op));
            }
        }
        for external in &module.externs {
            if let Some(effect) = raw_callee_internal_effect(&external.name) {
                effects.insert(external.local_name.as_str(), effect);
            }
        }
        Self(effects)
    }

    pub(super) fn get(&self, name: &str) -> Option<&InternalEffect> {
        self.0.get(name)
    }

    pub(super) fn raw_memory_op(&self, callee: &FuncRef) -> Option<RawMemoryOp> {
        match callee {
            FuncRef::Builtin(name) => raw_memory_op_from_name(name),
            FuncRef::User(name, _, _) => match self.get(name)? {
                InternalEffect::InternalAlloc { operation }
                | InternalEffect::UnsafeMemory { operation } => Some(*operation),
                _ => None,
            },
            FuncRef::Trait { .. } => None,
        }
    }

    /// 構造体のフィールドを読み出す際に参照する元のアドレスを求める。
    pub(super) fn load_address<'b>(&self, expr: &'b HirExpr) -> Option<&'b HirExpr> {
        let (op, args) = match &expr.kind {
            HirExprKind::Intrinsic { name, args, .. } => (raw_memory_op_from_intrinsic(name), args),
            HirExprKind::Call { callee, args } => (self.raw_memory_op(callee), args),
            _ => return None,
        };
        match op? {
            RawMemoryOp::Load => args.first(),
            _ => None,
        }
    }
}

pub(super) fn raw_memory_op_from_intrinsic(name: &str) -> Option<RawMemoryOp> {
    raw_memory_intrinsic_op_from_name(name)
}

/// 確認済みの型付き一括転送について、個数を表す整数リテラルを Resource IR に残す。
/// 外部関数や任意の同名関数には、標準ライブラリの 0 件時の契約を適用しない。
pub(super) fn preserve_checked_bulk_count(
    callee: &FuncRef,
    args: &[HirExpr],
    places: &mut [Place],
    env: &LoweringEnvironment,
) {
    let ([dst, src, count], [_, _, count_place]) = (args, places) else {
        return;
    };
    let HirExprKind::LiteralI32(value) = count.kind else {
        return;
    };
    let Some(function) = env.function(callee) else { return };
    if matches!(function.raw_memory_op, Some(RawMemoryOp::BulkCopy | RawMemoryOp::BulkMove))
        && type_is_raw_pointer(env.types, dst.ty)
        && type_is_raw_pointer(env.types, src.ty)
        && env.types.same_type(dst.ty, src.ty)
        && env.types.same_type(count.ty, env.types.i32())
        && (value != 0 || empty_transfer_returns_without_access(function, env))
    {
        *count_place = Place::i32_constant(value, count.ty);
    }
}

pub(super) fn raw_memory_call_uses_direct_raw_address(
    operation: &RawMemoryOp,
    args: &[HirExpr],
    types: &TypeCtx,
) -> bool {
    match operation {
        RawMemoryOp::Load
        | RawMemoryOp::Store
        | RawMemoryOp::LoadU8
        | RawMemoryOp::StoreU8
        | RawMemoryOp::Dealloc
        | RawMemoryOp::Realloc
        | RawMemoryOp::FillBytes
        | RawMemoryOp::Fill
        | RawMemoryOp::BulkCopy
        | RawMemoryOp::BulkMove => args
            .first()
            .map(|arg| !type_is_raw_pointer(types, arg.ty))
            .unwrap_or(true),
        RawMemoryOp::Alloc | RawMemoryOp::MemorySize | RawMemoryOp::MemoryGrow => true,
    }
}

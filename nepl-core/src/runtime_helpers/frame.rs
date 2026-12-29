//! 集成型の一時領域を自動で確保するため、アロケータと解放関数の依存先を検査する。
//! 判定は、参照と整数が同じ機械表現へ変換される前の HIR に対して行う。

use alloc::vec::Vec;

use crate::backend_scalar_type::BackendScalarType;
use crate::hir::{FuncRef, HirBlock, HirBody, HirExpr, HirExprKind, HirFunction};
use crate::types::{TypeCtx, TypeId, TypeKind};

pub(crate) fn scalar(ctx: &TypeCtx, ty: TypeId) -> bool {
    let kind = ctx.get_ref(ctx.resolve_named_type_id(ty));
    matches!(
        kind,
        TypeKind::Unit
            | TypeKind::Bool
            | TypeKind::Char
            | TypeKind::I32
            | TypeKind::F32
            | TypeKind::U8
    ) || BackendScalarType::from_type_kind(kind).is_some()
}

pub(crate) fn scalar_signature(ctx: &TypeCtx, f: &HirFunction) -> bool {
    scalar(ctx, f.result) && f.params.iter().all(|p| scalar(ctx, p.ty))
}

pub(crate) fn visit_block(block: &HirBlock, mut accept: impl FnMut(&HirExpr) -> bool) -> bool {
    use HirExprKind::*;
    let mut pending: Vec<_> = block.lines.iter().map(|line| &line.expr).collect();
    while let Some(expr) = pending.pop() {
        if !accept(expr) {
            return false;
        }
        match &expr.kind {
            Call { args, .. } | Intrinsic { args, .. } => pending.extend(args),
            CallIndirect { callee, args, .. } => {
                pending.push(callee);
                pending.extend(args);
            }
            Block(block) => pending.extend(block.lines.iter().map(|line| &line.expr)),
            Let { value, .. } | Set { value, .. } | AddrOf(value) | Deref(value) => pending.push(value),
            If { cond, then_branch, else_branch } => {
                pending.push(cond);
                pending.push(then_branch);
                pending.push(else_branch);
            }
            While { cond, body } => {
                pending.push(cond);
                pending.push(body);
            }
            Match { scrutinee, arms } => {
                pending.push(scrutinee);
                pending.extend(arms.iter().map(|arm| &arm.body));
            }
            StructConstruct { fields, .. } | TupleConstruct { items: fields } => pending.extend(fields),
            EnumConstruct { payload, .. } => pending.extend(payload.as_deref()),
            Var(_)
            | FnValue(_)
            | MemoizedFunctionValue(_)
            | LiteralI32(_)
            | LiteralI64(_)
            | LiteralF32(_)
            | LiteralBool(_)
            | LiteralStr(_)
            | Unit
            | Drop { .. } => {}
        }
    }
    true
}

pub(crate) fn closed_block(
    block: &HirBlock,
    allocates: &mut bool,
    mut accept: impl FnMut(&HirExpr) -> bool,
) -> bool {
    use HirExprKind::*;
    visit_block(block, |expr| {
        if !accept(expr) {
            return false;
        }
        match &expr.kind {
            Call { callee: FuncRef::User(..), .. } | CallIndirect { .. } => true,
            Intrinsic { name, .. } => matches!(
                name.as_str(), "get_field" | "size_of" | "align_of" | "unreachable"
            ),
            StructConstruct { .. } | TupleConstruct { .. } | EnumConstruct { .. } => {
                *allocates = true;
                true
            }
            AddrOf(_) | Deref(_) | Call { .. } | MemoizedFunctionValue(_) => false,
            _ => true,
        }
    })
}

/// 確保や解放の内部で同じランタイムを使った一時領域を必要とすると再帰する。
/// 静的に解決できる関数だけを呼び、引数、式、返値が数値となる場合だけ許可する。
pub(crate) fn scalar_runtime_body(
    ctx: &TypeCtx,
    f: &HirFunction,
    mut follow: impl FnMut(&str) -> bool,
) -> bool {
    if !scalar_signature(ctx, f) {
        return false;
    }
    let HirBody::Block(block) = &f.body else { return true };
    let mut allocates = false;
    let closed = closed_block(block, &mut allocates, |expr| {
        match &expr.kind {
            HirExprKind::Call { callee: FuncRef::User(name, ..), .. } => {
                if !follow(name) {
                    return false;
                }
            }
            HirExprKind::CallIndirect { .. } => return false,
            _ => {}
        }
        scalar(ctx, expr.ty)
    });
    closed && !allocates
}

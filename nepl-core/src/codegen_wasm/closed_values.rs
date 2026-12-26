//! 閉じた計算で、集成型の格納場所を次の反復に持ち越す必要があるかを判定する。
//! ホスト、利用者のアロケータ、アドレスを介した操作がある場合は、通常の確保を維持する。

use alloc::vec::Vec;
use wasm_encoder::Instruction;

use crate::backend_scalar_type::BackendScalarType;
use crate::hir::{FuncRef, HirBlock, HirBody, HirExprKind};
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::{FuncBodyLower, FuncLower};

fn scalar(ctx: &TypeCtx, ty: TypeId) -> bool {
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

/// 数値の組み込み演算だけを許す。メモリの読み書きや関数呼び出しを含む
/// 手書きの Wasm には、型だけから一時領域の寿命を推定できない。
fn numeric_instruction(op: &Instruction<'_>) -> bool {
    use Instruction::*;
    matches!(
        op,
        LocalGet(_)
            | LocalSet(_)
            | LocalTee(_)
            | I32Const(_)
            | I64Const(_)
            | F32Const(_)
            | F64Const(_)
            | I32Add
            | I32Sub
            | I32Mul
            | I32DivS
            | I32DivU
            | I32RemS
            | I32RemU
            | I64Add
            | I64Sub
            | I64Mul
            | I64DivS
            | I64DivU
            | I64RemS
            | I64RemU
            | I32Eq
            | I32Eqz
            | I32Ne
            | I32LtS
            | I32LtU
            | I32LeS
            | I32LeU
            | I32GtS
            | I32GtU
            | I32GeS
            | I32GeU
            | I64Eq
            | I64Eqz
            | I64Ne
            | I64LtS
            | I64LtU
            | I64LeS
            | I64LeU
            | I64GtS
            | I64GtU
            | I64GeS
            | I64GeU
            | I32And
            | I32Or
            | I32Xor
            | I32Shl
            | I32ShrU
            | I32ShrS
            | I64And
            | I64Or
            | I64Xor
            | I64Shl
            | I64ShrU
            | I64ShrS
            | I64ExtendI32S
            | I64ExtendI32U
            | I32WrapI64
            | F32Add
            | F32Sub
            | F32Mul
            | F32Div
            | F64Add
            | F64Sub
            | F64Mul
            | F64Div
    )
}

fn closed_block(block: &HirBlock, allocates: &mut bool) -> bool {
    use HirExprKind::*;
    let mut pending: Vec<_> = block.lines.iter().map(|line| &line.expr).collect();
    while let Some(expr) = pending.pop() {
        match &expr.kind {
            Call {
                callee: FuncRef::User(..),
                args,
            } => pending.extend(args),
            CallIndirect { callee, args, .. } => {
                pending.push(callee);
                pending.extend(args);
            }
            Intrinsic { name, args, .. }
                if matches!(
                    name.as_str(),
                    "get_field" | "size_of" | "align_of" | "unreachable"
                ) =>
            {
                pending.extend(args)
            }
            Block(block) => pending.extend(block.lines.iter().map(|line| &line.expr)),
            Let { value, .. } | Set { value, .. } => pending.push(value),
            If {
                cond,
                then_branch,
                else_branch,
            } => {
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
            StructConstruct { fields, .. } | TupleConstruct { items: fields } => {
                *allocates = true;
                pending.extend(fields);
            }
            EnumConstruct { payload, .. } => {
                *allocates = true;
                pending.extend(payload.as_deref());
            }
            Var(_)
            | FnValue(_)
            | LiteralI32(_)
            | LiteralF32(_)
            | LiteralBool(_)
            | LiteralStr(_)
            | Unit
            | Drop { .. } => {}
            AddrOf(_) | Deref(_) | Intrinsic { .. } | Call { .. } | MemoizedFunctionValue(_) => {
                return false
            }
        }
    }
    true
}

/// エントリの引数と結果には数値だけを許す。関数値を受け取る箇所を含め、
/// すべての呼び出し先は検査したモジュール内にある。
pub(super) fn eligible(ctx: &TypeCtx, entry: Option<&str>, functions: &[FuncLower<'_>]) -> bool {
    let mut found = false;
    let mut allocates = false;
    for function in functions {
        let FuncBodyLower::User(f) = function.body;
        let scalar_signature =
            || scalar(ctx, f.result) && f.params.iter().all(|p| scalar(ctx, p.ty));
        if entry == Some(f.name.as_str()) {
            if !scalar_signature() {
                return false;
            }
            found = true;
        }
        if f.raw_memory_op.is_some() {
            return false;
        }
        match &f.body {
            HirBody::Block(block) => {
                if !closed_block(block, &mut allocates) {
                    return false;
                }
            }
            HirBody::Wasm(block) => {
                if !scalar_signature()
                    || !block.lines.iter().all(|line| {
                        crate::wasm_shared::parse_wasm_line_with_lookup(line, |_| Some(0))
                            .is_ok_and(|ops| ops.iter().all(numeric_instruction))
                    })
                {
                    return false;
                }
            }
            HirBody::LlvmIr(_) => return false,
        }
    }
    found && allocates
}

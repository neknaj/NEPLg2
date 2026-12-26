//! 引数を順に読み、算術命令を一つ実行する関数の直接呼び出しを置換する。
//! 関数本体とテーブルの位置は関数値およびオブジェクト断片のために維持する。

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use wasm_encoder::{Instruction, ValType};

use crate::ast::Effect;
use crate::hir::HirBody;
use crate::types::TypeCtx;
use crate::wasm_shared::parse_wasm_line_with_lookup;

use super::{closed_values::scalar, FuncBodyLower, FuncLower};

type Op = Instruction<'static>;

pub(super) fn binary_signature(op: &Instruction<'_>) -> Option<(ValType, ValType)> {
    use Instruction::*;
    use ValType::*;
    Some(match op {
        I32Add | I32Sub | I32Mul | I32DivS | I32DivU | I32RemS | I32RemU | I32And | I32Or
        | I32Xor | I32Shl | I32ShrU | I32ShrS | I32Eq | I32Ne | I32LtS | I32LtU | I32LeS
        | I32LeU | I32GtS | I32GtU | I32GeS | I32GeU => (I32, I32),
        I64Add | I64Sub | I64Mul | I64DivS | I64DivU | I64RemS | I64RemU | I64And | I64Or
        | I64Xor | I64Shl | I64ShrU | I64ShrS => (I64, I64),
        I64Eq | I64Ne | I64LtS | I64LtU | I64LeS | I64LeU | I64GtS | I64GtU | I64GeS | I64GeU => {
            (I64, I32)
        }
        F32Add | F32Sub | F32Mul | F32Div => (F32, F32),
        F64Add | F64Sub | F64Mul | F64Div => (F64, F64),
        _ => return None,
    })
}

/// 引数の評価順と回数は呼び出し側の命令列に残る。除算などのトラップも
/// 元の命令に従う。引数を交換する関数や定数を含む関数は対象外とする。
fn direct_operation(ctx: &TypeCtx, function: &FuncLower<'_>) -> Option<Op> {
    use Instruction::*;

    let FuncBodyLower::User(f) = function.body;
    let HirBody::Wasm(block) = &f.body else {
        return None;
    };
    if f.effect != Effect::Pure
        || f.raw_memory_op.is_some()
        || f.params.len() != 2
        || !f.params.iter().all(|p| scalar(ctx, p.ty))
        || !scalar(ctx, f.result)
    {
        return None;
    }
    let mut body = Vec::with_capacity(3);
    for line in &block.lines {
        body.extend(
            parse_wasm_line_with_lookup(line, |name| {
                f.params
                    .iter()
                    .rposition(|p| p.name == name)
                    .map(|idx| idx as u32)
            })
            .ok()?,
        );
        if body.len() > 3 {
            return None;
        }
    }
    let [LocalGet(0), LocalGet(1), op] = body.as_slice() else {
        return None;
    };
    let (input, output) = binary_signature(op)?;
    if function.params != [input, input] || function.results != [output] {
        return None;
    }
    body.pop()
}

pub(super) fn direct_operations(
    ctx: &TypeCtx,
    functions: &[FuncLower<'_>],
    first: u32,
) -> BTreeMap<u32, Op> {
    functions
        .iter()
        .enumerate()
        .filter_map(|(i, f)| direct_operation(ctx, f).map(|op| (first + i as u32, op)))
        .collect()
}

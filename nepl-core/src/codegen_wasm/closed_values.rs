//! 閉じた計算で、集成型の格納場所を次の反復に持ち越す必要があるかを判定する。
//! ホスト、利用者のアロケータ、アドレスを介した操作がある場合は、通常の確保を維持する。

use wasm_encoder::Instruction;

use crate::hir::HirBody;
use crate::types::TypeCtx;

pub(super) use crate::runtime_helpers::frame::{closed_block, scalar};
use super::{FuncBodyLower, FuncLower};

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
            | I32Eqz
            | I64Eqz
            | I64ExtendI32S
            | I64ExtendI32U
            | I32WrapI64
    ) || super::arithmetic::binary_signature(op).is_some()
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
                if !closed_block(block, &mut allocates, |_| true) {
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

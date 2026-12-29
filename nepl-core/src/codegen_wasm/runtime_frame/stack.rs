//! 復帰順に解放する一時領域をヒープの区画にまとめる。
//! 先頭位置と残量は Wasm インスタンスごとに保持する。呼び出し側の値は
//! ローカル変数に退避するため、再帰呼び出しや外部からの再入でも混在しない。

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use wasm_encoder::{
    BlockType, CodeSection, ConstExpr, Function, FunctionSection, GlobalSection, GlobalType,
    Instruction::*, TypeSection, ValType, ValType::I32,
};

use super::{LocalMap, Ops, Runtime};

const CURSOR: u32 = 0;
const REMAINING: u32 = 1;
const MIN_BYTES: i32 = 4096;

pub(super) struct Saved {
    cursor: u32,
    remaining: u32,
}

impl Saved {
    pub(super) fn enter(
        locals: &mut LocalMap,
        runtime: Runtime,
        base: u32,
        size: i32,
        ops: &mut Ops,
    ) -> Self {
        let cursor = locals.alloc_temp(I32);
        let remaining = locals.alloc_temp(I32);
        ops.extend([
            GlobalGet(CURSOR),
            LocalSet(cursor),
            GlobalGet(REMAINING),
            LocalSet(remaining),
            I32Const(size),
            Call(runtime.enter),
            LocalSet(base),
        ]);
        Self { cursor, remaining }
    }

    pub(super) fn leave(self, runtime: Runtime, base: u32, size: i32, ops: &mut Ops) {
        ops.extend([
            LocalGet(base),
            I32Const(size),
            LocalGet(self.cursor),
            LocalGet(self.remaining),
            Call(runtime.enter + 1),
        ]);
    }
}

/// 既存区画の残量に収まらない場合だけ新しい区画を確保する。
/// まとめて確保できなければ、必要なサイズで一度だけ再試行する。
fn enter(runtime: Runtime) -> Function {
    let mut f = Function::new([(2, I32)]);
    let size = 0;
    let capacity = 1;
    let address = 2;
    #[rustfmt::skip]
    let ops = [
        LocalGet(size), GlobalGet(REMAINING), I32GtU, If(BlockType::Empty),
            LocalGet(size), I32Const(MIN_BYTES),
            LocalGet(size), I32Const(MIN_BYTES), I32GtU, Select,
            LocalTee(capacity), Call(runtime.alloc), LocalTee(address), I32Eqz,
            LocalGet(size), LocalGet(capacity), I32Ne, I32And, If(BlockType::Empty),
                LocalGet(size), LocalTee(capacity), Call(runtime.alloc), LocalSet(address),
            End,
            LocalGet(address), I32Eqz,
            LocalGet(address), I64ExtendI32U, LocalGet(capacity), I64ExtendI32U, I64Add,
            MemorySize(0), I64ExtendI32U, I64Const(16), I64Shl, I64GtU,
            I32Or, If(BlockType::Empty), Unreachable, End,
            LocalGet(address), GlobalSet(CURSOR),
            LocalGet(capacity), GlobalSet(REMAINING),
        End,
        GlobalGet(CURSOR),
        GlobalGet(CURSOR), LocalGet(size), I32Add, GlobalSet(CURSOR),
        GlobalGet(REMAINING), LocalGet(size), I32Sub, GlobalSet(REMAINING),
        End,
    ];
    for op in ops {
        f.instruction(&op);
    }
    f
}

/// 子の呼び出しは必ず元の残量を復元する。入場前の残量が要求より少なかった
/// 場合に限り、この呼び出しが区画を所有している。
fn leave(runtime: Runtime) -> Function {
    let mut f = Function::new([]);
    let address = 0;
    let size = 1;
    let cursor = 2;
    let remaining = 3;
    #[rustfmt::skip]
    let ops = [
        LocalGet(remaining), LocalGet(size), I32LtU, If(BlockType::Empty),
            LocalGet(address), LocalGet(size), GlobalGet(REMAINING), I32Add, Call(runtime.dealloc),
        End,
        LocalGet(cursor), GlobalSet(CURSOR),
        LocalGet(remaining), GlobalSet(REMAINING),
        End,
    ];
    for op in ops {
        f.instruction(&op);
    }
    f
}

pub(in crate::codegen_wasm) fn emit(
    runtime: Runtime,
    signatures: &BTreeMap<(Vec<ValType>, Vec<ValType>), u32>,
    types: &mut TypeSection,
    functions: &mut FunctionSection,
    code: &mut CodeSection,
) -> GlobalSection {
    let mut globals = GlobalSection::new();
    for _ in [CURSOR, REMAINING] {
        globals.global(
            GlobalType {
                val_type: I32,
                mutable: true,
                shared: false,
            },
            &ConstExpr::i32_const(0),
        );
    }
    let mut append = |params: &[ValType], results: &[ValType], body: Function| {
        let signature = signatures
            .get(&(params.to_vec(), results.to_vec()))
            .copied()
            .unwrap_or_else(|| {
                let index = types.len();
                types
                    .ty()
                    .function(params.iter().copied(), results.iter().copied());
                index
            });
        functions.function(signature);
        code.function(&body);
    };
    append(&[I32], &[I32], enter(runtime));
    append(&[I32; 4], &[], leave(runtime));
    globals
}

#[cfg(test)]
mod tests;

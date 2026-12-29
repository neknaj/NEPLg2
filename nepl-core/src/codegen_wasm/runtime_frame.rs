//! ランタイムが管理するヒープ上の関数ごとの一時領域。
//! 各構築式の格納位置を関数内で固定する。再帰呼び出しは別の領域を持ち、
//! 集成型の戻り値だけを呼び出し側の領域に複写してから解放する。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use wasm_encoder::{Instruction, ValType};

use crate::hir::{HirBody, HirFunction, HirModule};
use crate::layout::{is_aggregate_storage_type, storage_size_bytes};
use crate::types::{TypeCtx, TypeId};

use super::{
    closed_values::scalar, emit_alloc_call, emit_copy_linear_bytes, emit_linear_addr_from_local,
    FuncBodyLower, FuncLower, LocalMap,
};

pub(super) mod stack;

type Ops = Vec<Instruction<'static>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Runtime {
    pub(super) alloc: u32,
    pub(super) dealloc: u32,
    pub(super) enter: u32,
}

/// 確保・解放の依存先に一時領域が必要だと、領域の確保が再び自分を呼ぶ。
/// 到達する関数が数値だけを扱い、依存先が静的に決まる場合に限る。
fn scalar_runtime(
    ctx: &TypeCtx,
    functions: &[FuncLower<'_>],
    runtime: Runtime,
    indices: &BTreeMap<String, u32>,
    first: u32,
) -> bool {
    let mut pending = alloc::vec![runtime.alloc, runtime.dealloc];
    let mut seen = BTreeSet::new();
    while let Some(idx) = pending.pop() {
        if !seen.insert(idx) {
            continue;
        }
        let Some(f) = idx.checked_sub(first).and_then(|n| functions.get(n as usize)) else {
            return false;
        };
        let FuncBodyLower::User(f) = f.body;
        if !crate::runtime_helpers::frame::scalar_runtime_body(ctx, f, |name| {
            let Some(&target) = indices.get(name) else { return false };
            pending.push(target);
            true
        }) {
            return false;
        }
    }
    true
}

/// 外部との受け渡しを数値に限定し、集成型を返すモジュール内の関数だけに
/// 戻り値の格納先を渡す。手書きの Wasm からの呼び出しは元の規約を維持する。
pub(super) fn prepare(
    ctx: &TypeCtx,
    module: &HirModule,
    functions: &mut [FuncLower<'_>],
    runtime: Runtime,
    indices: &BTreeMap<String, u32>,
    first: u32,
) -> Option<Runtime> {
    let entry = module.entry.as_deref()?;
    if !scalar_runtime(ctx, functions, runtime, indices, first) {
        return None;
    }
    if !module.externs.iter().all(|f| {
        scalar(ctx, f.result) && f.params.iter().all(|&ty| scalar(ctx, ty))
    }) {
        return None;
    }
    let mut found = false;
    for function in functions.iter() {
        let FuncBodyLower::User(f) = function.body;
        let scalar_signature =
            || scalar(ctx, f.result) && f.params.iter().all(|p| scalar(ctx, p.ty));
        if f.name == entry {
            if !scalar_signature() {
                return None;
            }
            found = true;
        }
        if let HirBody::Wasm(body) = &f.body {
            if !scalar_signature() {
                return None;
            }
            for line in &body.lines {
                let ops = crate::wasm_shared::parse_wasm_line_with_lookup(line, |_| Some(0)).ok()?;
                if ops.iter().any(|op| {
                    matches!(op, Instruction::Call(_) | Instruction::CallIndirect { .. }
                        | Instruction::GlobalGet(_) | Instruction::GlobalSet(_))
                }) {
                    return None;
                }
            }
        }
    }
    if !found {
        return None;
    }
    // 最後の引数は呼び出し側が確保する戻り値の格納先である。
    for function in functions {
        let FuncBodyLower::User(f) = function.body;
        if is_aggregate_storage_type(ctx, f.result) {
            function.params.push(ValType::I32);
        }
    }
    Some(runtime)
}

#[derive(Debug, Default)]
pub(super) struct Frame {
    base: Option<u32>,
    size: i32,
    mutable: BTreeSet<u32>,
}

impl LocalMap {
    pub(super) fn begin_frame(
        &mut self,
        ctx: &TypeCtx,
        function: &HirFunction,
        insts: &mut Ops,
    ) -> Option<(u32, i32)> {
        self.frame.as_ref()?;
        let output = is_aggregate_storage_type(ctx, function.result).then(|| {
            (self.register_anonymous_param(), storage_size_bytes(ctx, function.result) as i32)
        });
        for p in &function.params {
            if p.mutable && is_aggregate_storage_type(ctx, p.ty) {
                if let Some(idx) = self.lookup(&p.name) {
                    insts.push(Instruction::LocalGet(idx));
                    self.new_mutable_binding(ctx, idx, p.ty, insts);
                }
            }
        }
        output
    }

    /// 領域の大きさは本体の生成後に確定する。確保が必要な関数だけに
    /// 前処理を挿入する。データ領域の終端と空きリストの操作はランタイムに委ねる。
    pub(super) fn end_frame(
        &mut self,
        runtime: Runtime,
        result: Option<(u32, i32)>,
        insts: &mut Ops,
    ) -> bool {
        use Instruction::*;
        let Some(frame) = self.frame.take() else { return false };
        let stack = frame.base.map(|base| {
            let mut body = core::mem::take(insts);
            let saved = stack::Saved::enter(self, runtime, base, frame.size, insts);
            insts.append(&mut body);
            (saved, base)
        });
        if let Some((dst, size)) = result {
            let src = self.alloc_temp(ValType::I32);
            insts.push(LocalSet(src));
            emit_copy_linear_bytes(dst, 0, src, 0, size, insts);
            insts.push(LocalGet(dst));
        }
        if let Some((saved, base)) = stack {
            saved.leave(runtime, base, frame.size, insts);
            return true;
        }
        false
    }

    /// 格納位置は 8 バイト境界にそろえる。既存領域の外へはみ出す加算を避ける。
    pub(super) fn emit_frame_slot(&mut self, size: i32, insts: &mut Ops) -> bool {
        let Some(frame) = &self.frame else { return false };
        let offset = frame.size;
        let Some(end) = offset.checked_add(size).and_then(|n| n.checked_add(7)) else {
            return false;
        };
        let base = frame.base.unwrap_or_else(|| self.alloc_temp(ValType::I32));
        let frame = self.frame.as_mut().unwrap();
        frame.base = Some(base);
        frame.size = end & !7;
        emit_linear_addr_from_local(base, offset, insts);
        true
    }

    pub(super) fn emit_result_argument(
        &mut self,
        ctx: &TypeCtx,
        ty: TypeId,
        insts: &mut Ops,
    ) -> bool {
        if self.frame.is_none() || !is_aggregate_storage_type(ctx, ty) {
            return false;
        }
        emit_alloc_call(self, insts, storage_size_bytes(ctx, ty) as i32);
        true
    }

    /// ループをまたぐ可変変数の格納先は、代入式を再評価しても変わらない。
    /// 参照はこの位置を指し、値渡しでは読み出した時点の内容を保存する。
    pub(super) fn new_mutable_binding(
        &mut self,
        ctx: &TypeCtx,
        idx: u32,
        ty: TypeId,
        insts: &mut Ops,
    ) -> bool {
        if self.frame.is_none() || !is_aggregate_storage_type(ctx, ty) {
            return false;
        }
        self.frame.as_mut().unwrap().mutable.insert(idx);
        emit_alloc_call(self, insts, storage_size_bytes(ctx, ty) as i32);
        insts.push(Instruction::LocalSet(idx));
        self.write_binding(ctx, idx, ty, insts);
        true
    }

    pub(super) fn stable_binding(&self, idx: u32) -> bool {
        self.frame.as_ref().is_some_and(|f| f.mutable.contains(&idx))
    }

    pub(super) fn write_binding(&mut self, ctx: &TypeCtx, idx: u32, ty: TypeId, insts: &mut Ops) {
        let src = self.alloc_temp(ValType::I32);
        insts.push(Instruction::LocalSet(src));
        emit_copy_linear_bytes(idx, 0, src, 0, storage_size_bytes(ctx, ty) as i32, insts);
    }

    pub(super) fn read_binding(&mut self, ctx: &TypeCtx, idx: u32, ty: TypeId, insts: &mut Ops) {
        if self.stable_binding(idx) && is_aggregate_storage_type(ctx, ty) {
            let size = storage_size_bytes(ctx, ty) as i32;
            let dst = self.alloc_temp(ValType::I32);
            emit_alloc_call(self, insts, size);
            insts.push(Instruction::LocalSet(dst));
            emit_copy_linear_bytes(dst, 0, idx, 0, size, insts);
            insts.push(Instruction::LocalGet(dst));
        } else {
            insts.push(Instruction::LocalGet(idx));
        }
    }
}

//! 直接の末尾自己呼び出しを、引数を更新して関数本体の先頭へ戻る分岐にする。

use alloc::vec::Vec;
use wasm_encoder::{BlockType, Instruction, ValType};

use super::{closed_values::scalar, FuncBodyLower, FuncLower, LoweredUserWasmInstructionStream};
use crate::hir::HirBody;
use crate::types::TypeCtx;

type Op = Instruction<'static>;

/// 復帰までに別の命令がない呼び出しと、そこから外側のループまでの深さを得る。
/// if の両腕は同じ継続を持つ。後処理や結果の変換があれば末尾位置を失う。
fn sites(body: &[Op], index: u32) -> Vec<(usize, u32)> {
    let mut sites = Vec::new();
    let mut continuations = Vec::new();
    let mut tail = true;
    for (pos, op) in body.iter().enumerate().rev() {
        match op {
            Op::End => continuations.push(tail),
            Op::Else => tail = *continuations.last().unwrap_or(&false),
            Op::If(_) | Op::Block(_) | Op::Loop(_) => {
                continuations.pop();
                tail = false;
            }
            // 関数の暗黙のラベルを指す分岐には、新しいラベルの深さの補正が必要になる。
            Op::Br(n) | Op::BrIf(n) if *n as usize >= continuations.len() => return Vec::new(),
            Op::BrTable(..) => return Vec::new(),
            Op::Call(callee) if tail && *callee == index => {
                sites.push((pos, continuations.len() as u32));
                tail = false;
            }
            _ => tail = false,
        }
    }
    sites
}

pub(super) fn lower(
    ctx: &TypeCtx,
    function: &FuncLower<'_>,
    index: u32,
    stream: &mut LoweredUserWasmInstructionStream,
) {
    let FuncBodyLower::User(f) = function.body;
    if !matches!(f.body, HirBody::Block(_))
        || !stream
            .instructions
            .iter()
            .any(|op| matches!(op, Op::Call(i) if *i == index))
        || !scalar(ctx, f.result)
        || !f.params.iter().all(|p| scalar(ctx, p.ty))
    {
        return;
    }
    let mut calls = sites(&stream.instructions, index);
    if calls.is_empty() {
        return;
    }
    let result = match function.results.as_slice() {
        [] => BlockType::Empty,
        [ty] => BlockType::Result(*ty),
        _ => return,
    };
    let params = function.params.len() as u32;
    // 通常の関数呼び出しで各ローカルに与えられる初期値を反復ごとに復元する。
    let mut reset = Vec::new();
    let mut next = params;
    for &(count, ty) in &stream.local_decls {
        let zero = match ty {
            ValType::I32 => Op::I32Const(0),
            ValType::I64 => Op::I64Const(0),
            ValType::F32 => Op::F32Const(0.0f32.into()),
            ValType::F64 => Op::F64Const(0.0f64.into()),
            _ => return,
        };
        for _ in 0..count {
            reset.extend([zero.clone(), Op::LocalSet(next)]);
            next += 1;
        }
    }
    let body = core::mem::take(&mut stream.instructions);
    let mut out = Vec::with_capacity(body.len() + 2 + calls.len() * params as usize + reset.len());
    out.push(Op::Loop(result));
    out.extend(reset);
    for (pos, op) in body.into_iter().enumerate() {
        if let Some(&(site, depth)) = calls.last() {
            if site == pos {
                // 実引数は元の順序で全て評価済みである。最後の値から取り出し、
                // 先行する仮引数の更新が後続の引数式を変えないようにする。
                out.extend((0..params).rev().map(Op::LocalSet));
                out.push(Op::Br(depth));
                calls.pop();
                continue;
            }
        }
        out.push(op);
    }
    out.push(Op::End);
    stream.instructions = out;
}

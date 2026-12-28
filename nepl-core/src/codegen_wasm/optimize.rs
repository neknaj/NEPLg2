//! 整数の定数と同じ基本ブロックで確定する局所変数を伝播する。
//! 呼び出しやメモリ操作の結果は未知とし、例外を起こし得る式の評価順を保つ。

use alloc::{vec, vec::Vec};
use wasm_encoder::{Instruction, ValType};

mod constant;
mod locals;

type Op = Instruction<'static>;

#[derive(Clone, Copy)]
enum Integer {
    Small(i32),
    Wide(i64),
}

impl Integer {
    fn from_op(op: Option<&Op>) -> Option<Self> {
        match op? {
            Op::I32Const(x) => Some(Self::Small(*x)),
            Op::I64Const(x) => Some(Self::Wide(*x)),
            _ => None,
        }
    }

    fn emit(self) -> Op {
        match self {
            Self::Small(x) => Op::I32Const(x),
            Self::Wide(x) => Op::I64Const(x),
        }
    }
}

fn discard(out: &mut Vec<Op>) {
    match out.last() {
        Some(
            Op::LocalGet(_) | Op::I32Const(_) | Op::I64Const(_) | Op::F32Const(_) | Op::F64Const(_),
        ) => {
            out.pop();
        }
        Some(Op::LocalTee(i)) => {
            let i = *i;
            *out.last_mut().unwrap() = Op::LocalSet(i);
        }
        _ => out.push(Op::Drop),
    }
}

// 右辺が定数のときだけ適用する。左辺の値を使わない演算でも左辺の評価は必要になる。
fn reduce(out: &mut Vec<Op>, op: Op) {
    use wasm_encoder::Instruction::*;
    if matches!(op, Drop) {
        discard(out);
        return;
    }
    let Some(rhs @ (I32Const(_) | I64Const(_))) = out.last() else {
        out.push(op);
        return;
    };
    if let Some(value) = constant::unary(&op, rhs) {
        *out.last_mut().unwrap() = value;
        return;
    }
    if let [.., lhs, _] = out.as_slice() {
        if let Some(value) = constant::binary(&op, lhs, rhs) {
            out.truncate(out.len() - 2);
            out.push(value);
            return;
        }
    }
    match (&op, rhs) {
        (I32Add | I32Sub | I32Or | I32Xor, I32Const(0))
        | (I64Add | I64Sub | I64Or | I64Xor, I64Const(0))
        | (I32And, I32Const(-1))
        | (I64And, I64Const(-1))
        | (I32Mul | I32DivS | I32DivU, I32Const(1))
        | (I64Mul | I64DivS | I64DivU, I64Const(1)) => {
            out.pop();
        }
        (I32Shl | I32ShrS | I32ShrU | I32Rotl | I32Rotr, I32Const(n)) if n & 31 == 0 => {
            out.pop();
        }
        (I64Shl | I64ShrS | I64ShrU | I64Rotl | I64Rotr, I64Const(n)) if n & 63 == 0 => {
            out.pop();
        }
        (I32Mul | I32And, I32Const(0))
        | (I64Mul | I64And, I64Const(0))
        | (I32Or, I32Const(-1))
        | (I64Or, I64Const(-1)) => {
            let value = out.pop().unwrap();
            discard(out);
            out.push(value);
        }
        (I32Eq, I32Const(0)) => *out.last_mut().unwrap() = I32Eqz,
        (I64Eq, I64Const(0)) => *out.last_mut().unwrap() = I64Eqz,
        (I32Mul | I32DivU, I32Const(n)) if (*n as u32).is_power_of_two() => {
            let shift = n.trailing_zeros() as i32;
            *out.last_mut().unwrap() = I32Const(shift);
            out.push(if matches!(op, I32Mul) {
                I32Shl
            } else {
                I32ShrU
            });
        }
        (I64Mul | I64DivU, I64Const(n)) if (*n as u64).is_power_of_two() => {
            let shift = n.trailing_zeros() as i64;
            *out.last_mut().unwrap() = I64Const(shift);
            out.push(if matches!(op, I64Mul) {
                I64Shl
            } else {
                I64ShrU
            });
        }
        _ => out.push(op),
    }
}

// 定数条件の if も同じ深さの分岐先を持つ。選択された分岐だけを block として残す。
// 各段で未選択の領域を読み飛ばすため、入れ子を含めて入力の走査は一度で済む。
#[derive(Clone, Copy)]
enum Arm {
    Both,
    Then,
    Else,
}

fn fold(body: &mut Vec<Op>, count: usize) {
    use wasm_encoder::Instruction::*;
    let mut known = Vec::<Option<(usize, Integer)>>::new();
    let mut epoch = 0;
    let mut arms = Vec::<Arm>::new();
    let mut skip = 0;
    let mut out = Vec::with_capacity(body.len());
    for mut op in body.drain(..) {
        if skip != 0 {
            match op {
                Block(_) | Loop(_) | If(_) => skip += 1,
                End => {
                    skip -= 1;
                    if skip == 0 {
                        arms.pop();
                        out.push(End);
                    }
                }
                Else if skip == 1 => skip = 0,
                _ => {}
            }
            continue;
        }
        match op {
            LocalGet(i) => {
                if let Some(Some((when, value))) = known.get(i as usize) {
                    if *when == epoch {
                        op = value.emit();
                    }
                }
            }
            LocalSet(i) | LocalTee(i) if (i as usize) < count => {
                let value = Integer::from_op(out.last());
                if known.is_empty() && value.is_some() {
                    known = vec![None; count];
                }
                if let Some(entry) = known.get_mut(i as usize) {
                    *entry = value.map(|n| (epoch, n));
                }
            }
            If(ty) => {
                epoch += 1;
                if let Some(I32Const(test)) = out.last() {
                    let then = *test != 0;
                    out.pop();
                    arms.push(if then { Arm::Then } else { Arm::Else });
                    skip = usize::from(!then);
                    op = Block(ty);
                } else {
                    arms.push(Arm::Both);
                }
            }
            Block(_) | Loop(_) => {
                epoch += 1;
                arms.push(Arm::Both);
            }
            Else => {
                epoch += 1;
                if matches!(arms.last(), Some(Arm::Then)) {
                    skip = 1;
                    continue;
                }
            }
            End => {
                epoch += 1;
                arms.pop();
            }
            Return | Br(_) | BrIf(_) | BrTable(..) | Unreachable => epoch += 1,
            _ => {}
        }
        reduce(&mut out, op);
    }
    *body = out;
}

pub(super) fn simplify(params: u32, decls: &mut Vec<(u32, ValType)>, body: &mut Vec<Op>) {
    if body
        .iter()
        .any(|op| matches!(op, Op::I32Const(_) | Op::I64Const(_)))
    {
        let count = params + decls.iter().map(|d| d.0).sum::<u32>();
        fold(body, count as usize);
    }
    locals::simplify(params, decls, body);
    // 未読の局所変数への代入を除くと、値を捨てる命令だけが残ることがある。
    if body.iter().any(|op| matches!(op, Op::Drop)) {
        body.dedup_by(|right, left| {
            if matches!(right, Op::Drop)
                && matches!(
                    left,
                    Op::LocalGet(_)
                        | Op::I32Const(_)
                        | Op::I64Const(_)
                        | Op::F32Const(_)
                        | Op::F64Const(_)
                )
            {
                *left = Op::Nop;
                return true;
            }
            false
        });
        body.retain(|op| !matches!(op, Op::Nop));
    }
}

#[cfg(test)]
mod tests;

//! 整数の定数命令だけを評価する。型が合わない場合やトラップが生じる場合は
//! 元の命令を実行時に残すため、置換する定数を返さない。

use wasm_encoder::Instruction as Op;

// 比較結果はオペランドの幅にかかわらず i32 の 0 または 1 になる。
fn flag(value: bool) -> Op<'static> {
    Op::I32Const(i32::from(value))
}

pub(super) fn unary(op: &Op<'_>, a: &Op<'_>) -> Option<Op<'static>> {
    use Op::*;
    Some(match (op, a) {
        (I32Eqz, I32Const(x)) => flag(*x == 0),
        (I64Eqz, I64Const(x)) => flag(*x == 0),
        (I32Clz, I32Const(x)) => I32Const(x.leading_zeros() as i32),
        (I32Ctz, I32Const(x)) => I32Const(x.trailing_zeros() as i32),
        (I32Popcnt, I32Const(x)) => I32Const(x.count_ones() as i32),
        (I64Clz, I64Const(x)) => I64Const(i64::from(x.leading_zeros())),
        (I64Ctz, I64Const(x)) => I64Const(i64::from(x.trailing_zeros())),
        (I64Popcnt, I64Const(x)) => I64Const(i64::from(x.count_ones())),
        (I32WrapI64, I64Const(x)) => I32Const(*x as i32),
        (I64ExtendI32S, I32Const(x)) => I64Const(i64::from(*x)),
        (I64ExtendI32U, I32Const(x)) => I64Const(i64::from(*x as u32)),
        (I32Extend8S, I32Const(x)) => I32Const(i32::from(*x as i8)),
        (I32Extend16S, I32Const(x)) => I32Const(i32::from(*x as i16)),
        (I64Extend8S, I64Const(x)) => I64Const(i64::from(*x as i8)),
        (I64Extend16S, I64Const(x)) => I64Const(i64::from(*x as i16)),
        (I64Extend32S, I64Const(x)) => I64Const(i64::from(*x as i32)),
        _ => return None,
    })
}

pub(super) fn binary(op: &Op<'_>, a: &Op<'_>, b: &Op<'_>) -> Option<Op<'static>> {
    match (a, b) {
        (Op::I32Const(x), Op::I32Const(y)) => binary32(op, *x, *y),
        (Op::I64Const(x), Op::I64Const(y)) => binary64(op, *x, *y),
        _ => None,
    }
}

// 符号付きの最小値を −1 で割ると商は表現範囲を超えるが、剰余は 0 である。
// 除数が 0 のときは、除算と剰余の両方でトラップを保持する。
fn binary32(op: &Op<'_>, x: i32, y: i32) -> Option<Op<'static>> {
    use Op::*;
    let (u, v) = (x as u32, y as u32);
    Some(match op {
        I32Add => I32Const(x.wrapping_add(y)),
        I32Sub => I32Const(x.wrapping_sub(y)),
        I32Mul => I32Const(x.wrapping_mul(y)),
        I32DivS => I32Const(x.checked_div(y)?),
        I32DivU => I32Const(u.checked_div(v)? as i32),
        I32RemS if y != 0 => I32Const(x.wrapping_rem(y)),
        I32RemU => I32Const(u.checked_rem(v)? as i32),
        I32And => I32Const(x & y),
        I32Or => I32Const(x | y),
        I32Xor => I32Const(x ^ y),
        I32Shl => I32Const(x.wrapping_shl(v)),
        I32ShrS => I32Const(x.wrapping_shr(v)),
        I32ShrU => I32Const(u.wrapping_shr(v) as i32),
        I32Rotl => I32Const(x.rotate_left(v)),
        I32Rotr => I32Const(x.rotate_right(v)),
        I32Eq => flag(x == y),
        I32Ne => flag(x != y),
        I32LtS => flag(x < y),
        I32LtU => flag(u < v),
        I32LeS => flag(x <= y),
        I32LeU => flag(u <= v),
        I32GtS => flag(x > y),
        I32GtU => flag(u > v),
        I32GeS => flag(x >= y),
        I32GeU => flag(u >= v),
        _ => return None,
    })
}

fn binary64(op: &Op<'_>, x: i64, y: i64) -> Option<Op<'static>> {
    use Op::*;
    let (u, v) = (x as u64, y as u64);
    // シフト量と回転量は 64 を法とするため、u32 に変換しても下位 6 ビットが残る。
    let shift = y as u32;
    Some(match op {
        I64Add => I64Const(x.wrapping_add(y)),
        I64Sub => I64Const(x.wrapping_sub(y)),
        I64Mul => I64Const(x.wrapping_mul(y)),
        I64DivS => I64Const(x.checked_div(y)?),
        I64DivU => I64Const(u.checked_div(v)? as i64),
        I64RemS if y != 0 => I64Const(x.wrapping_rem(y)),
        I64RemU => I64Const(u.checked_rem(v)? as i64),
        I64And => I64Const(x & y),
        I64Or => I64Const(x | y),
        I64Xor => I64Const(x ^ y),
        I64Shl => I64Const(x.wrapping_shl(shift)),
        I64ShrS => I64Const(x.wrapping_shr(shift)),
        I64ShrU => I64Const(u.wrapping_shr(shift) as i64),
        I64Rotl => I64Const(x.rotate_left(shift)),
        I64Rotr => I64Const(x.rotate_right(shift)),
        I64Eq => flag(x == y),
        I64Ne => flag(x != y),
        I64LtS => flag(x < y),
        I64LtU => flag(u < v),
        I64LeS => flag(x <= y),
        I64LeU => flag(u <= v),
        I64GtS => flag(x > y),
        I64GtU => flag(u > v),
        I64GeS => flag(x >= y),
        I64GeU => flag(u >= v),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{binary, unary, Op};
    use wasm_encoder::Instruction::*;

    fn expect(actual: Option<Op<'_>>, expected: Op<'_>) {
        let equal = match (&actual, &expected) {
            (Some(I32Const(x)), I32Const(y)) => x == y,
            (Some(I64Const(x)), I64Const(y)) => x == y,
            _ => false,
        };
        assert!(equal, "expected {expected:?}, got {actual:?}");
    }

    #[test]
    fn unary_results_have_the_wasm_width() {
        for (op, value, expected) in [
            (I32Eqz, I32Const(0), I32Const(1)),
            (I64Eqz, I64Const(1 << 40), I32Const(0)),
            (I64Eqz, I64Const(0), I32Const(1)),
            (I32Clz, I32Const(0), I32Const(32)),
            (I32Ctz, I32Const(8), I32Const(3)),
            (I32Popcnt, I32Const(-1), I32Const(32)),
            (I64Clz, I64Const(1), I64Const(63)),
            (I64Ctz, I64Const(0), I64Const(64)),
            (I64Popcnt, I64Const(-1), I64Const(64)),
            (I32WrapI64, I64Const(0x1_ffff_ffff), I32Const(-1)),
            (I64ExtendI32S, I32Const(-1), I64Const(-1)),
            (I64ExtendI32U, I32Const(-1), I64Const(0xffff_ffff)),
            (I32Extend8S, I32Const(0x180), I32Const(-128)),
            (I32Extend16S, I32Const(0x18000), I32Const(-32768)),
            (I64Extend8S, I64Const(0x180), I64Const(-128)),
            (I64Extend16S, I64Const(0x18000), I64Const(-32768)),
            (I64Extend32S, I64Const(0x1_8000_0000), I64Const(-2147483648)),
        ] {
            expect(unary(&op, &value), expected);
        }
    }

    #[test]
    fn arithmetic_wraps_and_division_preserves_signedness() {
        for (op, x, y, expected) in [
            (I32Add, i32::MAX, 1, i32::MIN),
            (I32Sub, i32::MIN, 1, i32::MAX),
            (I32Mul, i32::MIN, -1, i32::MIN),
            (I32DivS, -7, 2, -3),
            (I32DivU, -1, 2, i32::MAX),
            (I32RemS, -7, 2, -1),
            (I32RemU, -1, 4, 3),
            (I32RemS, i32::MIN, -1, 0),
        ] {
            expect(binary(&op, &I32Const(x), &I32Const(y)), I32Const(expected));
        }
        for (op, x, y, expected) in [
            (I64Add, i64::MAX, 1, i64::MIN),
            (I64Sub, i64::MIN, 1, i64::MAX),
            (I64Mul, i64::MIN, -1, i64::MIN),
            (I64DivS, -7, 2, -3),
            (I64DivU, -1, 2, i64::MAX),
            (I64RemS, -7, 2, -1),
            (I64RemU, -1, 4, 3),
            (I64RemS, i64::MIN, -1, 0),
        ] {
            expect(binary(&op, &I64Const(x), &I64Const(y)), I64Const(expected));
        }
    }

    #[test]
    fn traps_are_left_for_runtime() {
        for op in [I32DivS, I32DivU, I32RemS, I32RemU] {
            assert!(binary(&op, &I32Const(7), &I32Const(0)).is_none());
        }
        for op in [I64DivS, I64DivU, I64RemS, I64RemU] {
            assert!(binary(&op, &I64Const(7), &I64Const(0)).is_none());
        }
        assert!(binary(&I32DivS, &I32Const(i32::MIN), &I32Const(-1)).is_none());
        assert!(binary(&I64DivS, &I64Const(i64::MIN), &I64Const(-1)).is_none());
    }

    #[test]
    fn bit_operations_reduce_shift_counts_modulo_width() {
        for (op, x, y, expected) in [
            (I32And, 6, 3, 2),
            (I32Or, 6, 3, 7),
            (I32Xor, 6, 3, 5),
            (I32Shl, 1, -1, i32::MIN),
            (I32Shl, 5, 32, 5),
            (I32ShrS, i32::MIN, 63, -1),
            (I32ShrU, i32::MIN, 63, 1),
            (I32Rotl, i32::MIN, 33, 1),
            (I32Rotr, 1, 33, i32::MIN),
        ] {
            expect(binary(&op, &I32Const(x), &I32Const(y)), I32Const(expected));
        }
        for (op, x, y, expected) in [
            (I64And, 6, 3, 2),
            (I64Or, 6, 3, 7),
            (I64Xor, 6, 3, 5),
            (I64Shl, 1, -1, i64::MIN),
            (I64Shl, 5, 64, 5),
            (I64ShrS, i64::MIN, 127, -1),
            (I64ShrU, i64::MIN, 127, 1),
            (I64Rotl, i64::MIN, (1 << 40) + 1, 1),
            (I64Rotr, 1, 65, i64::MIN),
        ] {
            expect(binary(&op, &I64Const(x), &I64Const(y)), I64Const(expected));
        }
    }

    #[test]
    fn comparisons_return_i32_for_both_widths() {
        for (op32, op64, different, equal) in [
            (I32Eq, I64Eq, 0, 1),
            (I32Ne, I64Ne, 1, 0),
            (I32LtS, I64LtS, 1, 0),
            (I32LtU, I64LtU, 0, 0),
            (I32LeS, I64LeS, 1, 1),
            (I32LeU, I64LeU, 0, 1),
            (I32GtS, I64GtS, 0, 0),
            (I32GtU, I64GtU, 1, 0),
            (I32GeS, I64GeS, 0, 1),
            (I32GeU, I64GeU, 1, 1),
        ] {
            for (y, result) in [(1, different), (-1, equal)] {
                expect(binary(&op32, &I32Const(-1), &I32Const(y)), I32Const(result));
                let rhs = I64Const(i64::from(y));
                expect(binary(&op64, &I64Const(-1), &rhs), I32Const(result));
            }
        }
    }

    #[test]
    fn unknown_mismatched_and_float_operands_are_not_folded() {
        let nan = F32Const(wasm_encoder::Ieee32::new(0x7fc0_1234));
        assert!(unary(&I32Eqz, &LocalGet(0)).is_none());
        assert!(unary(&I32Eqz, &I64Const(0)).is_none());
        assert!(unary(&I32TruncF32S, &nan).is_none());
        assert!(binary(&I32Mul, &LocalGet(0), &I32Const(0)).is_none());
        assert!(binary(&I32Add, &I32Const(0), &I64Const(0)).is_none());
        assert!(binary(&I32Add, &I64Const(1), &I64Const(2)).is_none());
        assert!(binary(&I64Eqz, &I64Const(1), &I64Const(2)).is_none());
        assert!(binary(&F32Add, &nan, &nan).is_none());
    }
}

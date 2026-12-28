use super::*;
use wasm_encoder::{BlockType, Instruction::*, ValType};

#[test]
fn folded_local_has_no_storage_and_leaves_only_the_result() {
    let mut slots = vec![(1, ValType::I32)];
    let mut body = vec![
        I32Const(2),
        I32Const(5),
        I32Mul,
        LocalSet(0),
        LocalGet(0),
        I32Const(32),
        I32Add,
    ];
    simplify(0, &mut slots, &mut body);
    assert!(slots.is_empty());
    assert!(matches!(body.as_slice(), [I32Const(42)]));
}

#[test]
fn reducing_a_product_to_zero_preserves_calls_and_traps() {
    let mut body = vec![
        Call(1),
        I32Const(0),
        I32Mul,
        I32Const(5),
        I32Const(0),
        I32DivS,
        I32Const(0),
        I32And,
    ];
    simplify(0, &mut Vec::new(), &mut body);
    assert!(matches!(
        body.as_slice(),
        [
            Call(1),
            Drop,
            I32Const(0),
            I32Const(5),
            I32Const(0),
            I32DivS,
            Drop,
            I32Const(0)
        ]
    ));
}

#[test]
fn shifts_use_the_integer_width_and_keep_signed_division() {
    let mut body = vec![
        LocalGet(0),
        I32Const(32),
        I32Shl,
        I32Const(4),
        I32DivS,
        LocalGet(1),
        I64Const(-64),
        I64Rotl,
        I64Const(8),
        I64DivU,
    ];
    simplify(2, &mut Vec::new(), &mut body);
    assert!(matches!(
        body.as_slice(),
        [
            LocalGet(0),
            I32Const(4),
            I32DivS,
            LocalGet(1),
            I64Const(3),
            I64ShrU
        ]
    ));
}

#[test]
fn locals_are_unknown_at_loop_headers_and_branch_joins() {
    let mut body = vec![
        I32Const(3),
        LocalSet(0),
        Loop(BlockType::Empty),
        LocalGet(0),
        I32Const(1),
        I32Sub,
        LocalTee(0),
        BrIf(0),
        End,
        LocalGet(1),
        If(BlockType::Empty),
        I32Const(3),
        LocalSet(0),
        Else,
        I32Const(5),
        LocalSet(0),
        End,
        LocalGet(0),
    ];
    simplify(2, &mut Vec::new(), &mut body);
    assert!(matches!(
        body.as_slice(),
        [
            I32Const(3),
            LocalSet(0),
            Loop(_),
            LocalGet(0),
            I32Const(1),
            I32Sub,
            LocalTee(0),
            BrIf(0),
            End,
            LocalGet(1),
            If(_),
            I32Const(3),
            LocalSet(0),
            Else,
            I32Const(5),
            LocalSet(0),
            End,
            LocalGet(0)
        ]
    ));
}

#[test]
fn constant_if_keeps_the_label_and_only_the_selected_arm() {
    let ty = BlockType::Result(ValType::I32);
    let mut body = vec![
        I32Const(1),
        If(ty),
        I32Const(0),
        If(ty),
        Call(2),
        Else,
        I32Const(9),
        Br(1),
        End,
        Else,
        LocalGet(0),
        If(ty),
        Call(3),
        Else,
        Call(4),
        End,
        End,
    ];
    simplify(1, &mut Vec::new(), &mut body);
    assert!(matches!(
        body.as_slice(),
        [Block(_), Block(_), I32Const(9), Br(1), End, End]
    ));
}

#[test]
fn a_skipped_arm_cannot_supply_a_constant_after_a_branch() {
    let mut body = vec![
        I32Const(1),
        If(BlockType::Empty),
        LocalGet(0),
        BrIf(0),
        I32Const(7),
        LocalSet(1),
        Else,
        I32Const(9),
        LocalSet(1),
        End,
        LocalGet(1),
    ];
    simplify(2, &mut Vec::new(), &mut body);
    assert!(matches!(
        body.as_slice(),
        [
            Block(_),
            LocalGet(0),
            BrIf(0),
            I32Const(7),
            LocalSet(1),
            End,
            LocalGet(1)
        ]
    ));
}

#[test]
fn signed_extremes_retain_the_trap_and_fold_the_remainder() {
    let mut body = vec![
        I64Const(i64::MIN),
        I64Const(-1),
        I64DivS,
        I64Const(i64::MIN),
        I64Const(-1),
        I64RemS,
    ];
    simplify(0, &mut Vec::new(), &mut body);
    assert!(matches!(
        body.as_slice(),
        [I64Const(i64::MIN), I64Const(-1), I64DivS, I64Const(0)]
    ));
}

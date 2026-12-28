use super::{emit_ll_from_module, tests::parse_module};

/// ループを含む関数でも固定長の格納先は入口に属する。
/// 初期化する値の計算と書き込みは対応する基本ブロックに残る。
fn assert_entry_slots(ir: &str) {
    let mut label = "";
    let mut allocated = false;
    let mut stored_in_loop = false;
    for line in ir.lines().map(str::trim) {
        if line.ends_with(':') {
            label = line;
        } else if line.contains(" = alloca ") {
            assert_eq!(label, "entry:", "{line}\n{ir}");
            assert!(!line.contains("alloca void"), "{ir}");
            allocated = true;
        } else if line.starts_with("store ") && label.starts_with("while_body_") {
            stored_in_loop = true;
        }
    }
    assert!(allocated && stored_in_loop, "{ir}");
}

#[test]
fn loop_locals_and_indirect_call_results_use_entry_slots() {
    let module = parse_module(
        r#"#target llvm
#entry main
#no_prelude

fn keep %fn i32 i32 \x: x

fn run %fn bool i32 \flag:
    let mut active flag
    let mut result 0
    while active:
        do:
            let input 42
            let callback %fn i32 i32 @keep
            let selected if true input 0
            set result callback selected
            set active false
    result

fn main %fn void i32 \void:
    run true
"#,
    );
    let ir = emit_ll_from_module(&module).unwrap();
    assert!(
        ir.contains("calli_case_") && ir.contains("if_then_"),
        "{ir}"
    );
    assert!(!ir.contains("__nepl_fallback_alloc"), "{ir}");
    assert_entry_slots(&ir);
}

#[test]
fn enum_payload_and_join_slots_do_not_grow_the_loop_stack() {
    let module = parse_module(
        r#"#target llvm
#entry main
#no_prelude

enum Choice:
    Value %i32
    Empty

fn main %fn void i32 \void:
    let mut active true
    let mut result 0
    while active:
        do:
            let input 42
            let choice Choice::Value input
            let next match choice:
                Choice::Value value: value
                Choice::Empty: 0
            set result next
            set active false
    result
"#,
    );
    let ir = emit_ll_from_module(&module).unwrap();
    assert!(ir.contains("match_arm_"), "{ir}");
    assert_entry_slots(&ir);
}

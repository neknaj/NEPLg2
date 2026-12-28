mod harness;

use harness::compile_src;
use wasmi::{Engine, Linker, Module, Store};

fn run(src: &str, n: i32, initial: i32) -> i32 {
    let engine = Engine::default();
    let wasm = compile_src(src);
    let module = Module::new(&engine, &wasm[..]).unwrap();
    let mut store = Store::new(&engine, ());
    let instance = Linker::new(&engine)
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    instance
        .get_typed_func::<(i32, i32), i32>(&store, "main")
        .unwrap()
        .call(&mut store, (n, initial))
        .unwrap()
}

#[test]
fn long_sum_uses_the_previous_arguments_and_a_constant_call_depth() {
    let src = include_str!("../../benchmarks/tail-recursion/main.nepl");
    assert_eq!(run(src, 1_000_000, 17), (500_000_500_000i64 + 17) as i32);
    assert_eq!(run(src, -1, 17), 17);
}

#[test]
fn nested_tail_arms_update_swapped_arguments_together() {
    let src = r#"#entry run
#target core
#no_prelude
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *

fn rotate %fn i32 fn i32 fn i32 i32 \n\a\b:
    let next sub n 1
    if gt n 1:
        then: rotate next b a
        else: if eq n 1 rotate next b a sub a b

pub fn run %fn i32 fn i32 i32 \n\initial:
    rotate n initial 3
"#;
    assert_eq!(run(src, 50_001, 40), -37);
    assert_eq!(run(src, 50_000, 40), 37);
}

#[test]
fn a_value_consumed_after_an_if_is_not_a_tail_result() {
    let src = r#"#entry run
#target core
#no_prelude
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *

pub fn run %fn i32 fn i32 i32 \n\initial:
    add 1 if le n 0 initial run sub n 1 initial
"#;
    assert_eq!(run(src, 7, 12), 20);
}

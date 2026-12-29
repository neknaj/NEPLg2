mod harness;

use harness::compile_src;
use wasmi::{Engine, Linker, Module, Store};
use wasmparser::{Operator, Parser, Payload};

/// 生の算術関数には呼び出しがないため、テストごとにモジュール全体を検査する。
fn calls(bytes: &[u8]) -> (usize, usize) {
    let mut direct = 0;
    let mut indirect = 0;
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::CodeSectionEntry(body) = payload.unwrap() {
            for op in body.get_operators_reader().unwrap() {
                match op.unwrap() {
                    Operator::Call { .. } => direct += 1,
                    Operator::CallIndirect { .. } => indirect += 1,
                    _ => {}
                }
            }
        }
    }
    (direct, indirect)
}

fn arithmetic(body: &str, effect: &str) -> Vec<u8> {
    compile_src(&format!(
        r#"#target core
#entry main
#no_prelude
fn combine %{effect}fn i32 {effect}fn i32 i32 \a\b:
    #wasm:
        {body}
fn main %{effect}fn i32 {effect}fn i32 i32 \a\b:
    combine a b
"#
    ))
}

fn run(bytes: &[u8], a: i32, b: i32) -> Result<i32, wasmi::core::Trap> {
    let engine = Engine::default();
    let mut store = Store::new(&engine, ());
    let module = Module::new(&engine, bytes).unwrap();
    let instance = Linker::new(&engine)
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    instance
        .get_typed_func::<(i32, i32), i32>(&store, "main")
        .unwrap()
        .call(&mut store, (a, b))
}

#[test]
fn direct_arithmetic_uses_the_selected_instruction_and_wasm_traps() {
    use wasmi::core::TrapCode;
    let signed = arithmetic("local.get $a\n        local.get $b\n        i32.div_s", "");
    let unsigned = arithmetic("local.get $a\n        local.get $b\n        i32.div_u", "");
    let shift = arithmetic("local.get $a\n        local.get $b\n        i32.shl", "");
    for module in [&signed, &unsigned, &shift] {
        assert_eq!(calls(module), (0, 0));
    }
    assert_eq!(run(&signed, -7, 2).unwrap(), -3);
    assert_eq!(run(&unsigned, -7, 2).unwrap(), (-7i32 as u32 / 2) as i32);
    assert_eq!(run(&shift, 3, 33).unwrap(), 6);
    assert!(matches!(
        run(&signed, 1, 0).unwrap_err().trap_code(),
        Some(TrapCode::IntegerDivisionByZero)
    ));
    assert!(matches!(
        run(&signed, i32::MIN, -1).unwrap_err().trap_code(),
        Some(TrapCode::IntegerOverflow)
    ));
}

#[test]
fn reversed_repeated_and_impure_parameters_keep_the_call() {
    for (body, effect, expected) in [
        ("local.get $b\n        local.get $a\n        i32.sub", "", -42),
        ("local.get $a\n        local.get $a\n        i32.add", "", 180),
        ("local.get $a\n        local.get $b\n        i32.sub", "impure ", 42),
        ("local.get $a\n        local.get $b\n        i32.add\n        i32.const 1\n        i32.add", "", 139),
    ] {
        let bytes = arithmetic(body, effect);
        assert_eq!(calls(&bytes), (1, 0), "{body}");
        assert_eq!(run(&bytes, 90, 48).unwrap(), expected, "{body}");
    }
}

#[test]
fn direct_and_indirect_arithmetic_share_the_same_function() {
    let source = r#"#target core
#entry main
#no_prelude
fn combine %fn i32 fn i32 i32 \a\b:
    #wasm:
        local.get $a
        local.get $b
        i32.sub
fn apply %fn fn i32 fn i32 i32 i32 \f:
    f 90 48
fn main %fn i32 fn i32 i32 \a\b:
    combine combine a b apply @combine
"#;
    let dynamic = source.replace(
        "    combine combine a b apply @combine",
        "    let mut operation %fn i32 fn i32 i32 @combine\n    combine combine a b apply operation",
    );
    for (input, indirect) in [(source, 0), (dynamic.as_str(), 1)] {
        let bytes = compile_src(input);
        assert_eq!(calls(&bytes), (1, indirect));
        assert_eq!(run(&bytes, 47, 2).unwrap(), 3);
    }
}

#[test]
fn arithmetic_after_imports_preserves_argument_order_and_effects() {
    let bytes = compile_src(
        r#"#target core
#entry main
#no_prelude
#extern "env" "visit" fn visit %impure fn i32 i32
fn combine %fn i32 fn i32 i32 \a\b:
    #wasm:
        local.get $a
        local.get $b
        i32.sub
fn main %impure fn void i32 \void:
    combine visit 67 visit 25
"#,
    );
    assert_eq!(calls(&bytes), (2, 0));
    let engine = Engine::default();
    let mut store = Store::new(&engine, Vec::<i32>::new());
    let module = Module::new(&engine, &bytes[..]).unwrap();
    let mut linker = Linker::new(&engine);
    linker
        .func_wrap(
            "env",
            "visit",
            |mut caller: wasmi::Caller<'_, Vec<i32>>, x: i32| {
                caller.data_mut().push(x);
                x
            },
        )
        .unwrap();
    let instance = linker
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    let main = instance.get_typed_func::<(), i32>(&store, "main").unwrap();
    assert_eq!(main.call(&mut store, ()).unwrap(), 42);
    assert_eq!(&store.data()[..], &[67, 25]);
}

#[test]
fn wide_integer_comparison_and_ieee_division_keep_their_result_types() {
    use wasmi::core::{F32, F64};
    for (ty, result, instruction) in [
        ("i64", "bool", "i64.lt_u"),
        ("f32", "f32", "f32.div"),
        ("f64", "f64", "f64.div"),
    ] {
        let bytes = compile_src(&format!(
            r#"#target core
#entry main
#no_prelude
fn combine %fn {ty} fn {ty} {result} \a\b:
    #wasm:
        local.get $a
        local.get $b
        {instruction}
fn main %fn {ty} fn {ty} {result} \a\b:
    combine a b
"#
        ));
        assert_eq!(calls(&bytes), (0, 0), "{ty}");
        let engine = Engine::default();
        let mut store = Store::new(&engine, ());
        let module = Module::new(&engine, &bytes[..]).unwrap();
        let instance = Linker::new(&engine)
            .instantiate(&mut store, &module)
            .unwrap()
            .start(&mut store)
            .unwrap();
        match ty {
            "i64" => {
                let f = instance
                    .get_typed_func::<(i64, i64), i32>(&store, "main")
                    .unwrap();
                assert_eq!(f.call(&mut store, (0, -1)).unwrap(), 1);
                assert_eq!(f.call(&mut store, (-1, 0)).unwrap(), 0);
            }
            "f32" => {
                let f = instance
                    .get_typed_func::<(F32, F32), F32>(&store, "main")
                    .unwrap();
                let n = f
                    .call(&mut store, (F32::from(1.0f32), F32::from(-0.0f32)))
                    .unwrap();
                assert_eq!(f32::from(n), f32::NEG_INFINITY);
            }
            _ => {
                let f = instance
                    .get_typed_func::<(F64, F64), F64>(&store, "main")
                    .unwrap();
                let n = f
                    .call(&mut store, (F64::from(0.0f64), F64::from(0.0f64)))
                    .unwrap();
                assert!(f64::from(n).is_nan());
            }
        }
    }
}

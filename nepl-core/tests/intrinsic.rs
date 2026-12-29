mod harness;

use harness::{run_main_i32, run_main_wasi_i32_raw_memory_boundary};

#[test]
fn intrinsic_size_and_align_direct() {
    let src = r#"
#target wasm
#entry main
#indent 4
#import "core/math" as *
#import "core/mem" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *

fn main %fn void i32 \void:
    let s_i64 %i32 size_of<i64>;
    let a_i64 %i32 align_of<i64>;
    let s_f64 %i32 size_of<f64>;
    let a_f64 %i32 align_of<f64>;
    if:
        and eq s_i64 8 and eq a_i64 8 and eq s_f64 8 eq a_f64 8
        then:
            0
        else:
            1
"#;
    assert_eq!(run_main_i32(src), 0);
}

#[test]
fn intrinsic_size_and_align_neplg21_type_marker() {
    let src = r#"
#target wasm
#entry main
#indent 4
#import "core/math" as *
#import "core/mem" as *

struct Pair:
    left %i32
    right %i32

fn pair_size %fn void i32 \void:
    size_of %Pair

fn main %fn void i32 \void:
    let s_i32 %i32 size_of %i32
    let a_pair %i32 align_of %Pair
    let pair_size0 %i32 pair_size
    if and eq s_i32 4 and eq pair_size0 8 ge a_pair 1 0 1
"#;
    assert_eq!(run_main_i32(src), 0);
}

#[test]
fn intrinsic_load_store_i64() {
    let src = r#"
#target wasi
#entry main
#indent 4
#import "core/math" as *
#import "core/mem" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/cast" as *

fn main %fn void i32 \void:
    let p %i32 alloc_raw 8;
    let a %i64 cast 12345;
    let b %i64 cast 67890;
    let v %i64 add a b;
    store<i64> p v;
    let got %i64 load<i64> p;
    dealloc_raw p 8;
    if eq got v 0 1
"#;
    assert_eq!(run_main_wasi_i32_raw_memory_boundary(src), 0);
}

#[test]
fn intrinsic_load_store_f64() {
    let src = r#"
#target wasi
#entry main
#indent 4
#import "core/math" as *
#import "core/mem" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/cast" as *

fn main %fn void i32 \void:
    let p %i32 alloc_raw 8;
    let v %f64 cast 42;
    store<f64> p v;
    let got %f64 load<f64> p;
    dealloc_raw p 8;
    if eq got v 0 1
"#;
    assert_eq!(run_main_wasi_i32_raw_memory_boundary(src), 0);
}

#[test]
fn intrinsic_load_store_unit_no_stack_leak() {
    let src = r#"
#target wasm
#entry main
#indent 4
#import "core/result" as *

fn main %fn void i32 \void:
    let r %Result unit str Result<unit, str>::Ok unit;
    match r:
        Result::Ok _u:
            0
        Result::Err _e:
            1
"#;
    assert_eq!(run_main_i32(src), 0);
}

#[test]
fn intrinsic_unreachable_satisfies_a_non_unit_result() {
    use wasmi::{core::F64, core::TrapCode, Engine, Linker, Module, Store};

    let bytes = harness::compile_src(
        r#"#target core
#entry main
#no_prelude
fn main %fn void f64 \void:
    #intrinsic "unreachable"
"#,
    );
    let engine = Engine::default();
    let mut store = Store::new(&engine, ());
    let module = Module::new(&engine, &bytes[..]).unwrap();
    let instance = Linker::new(&engine)
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    let main = instance.get_typed_func::<(), F64>(&store, "main").unwrap();
    assert!(matches!(
        main.call(&mut store, ()).unwrap_err().trap_code(),
        Some(TrapCode::UnreachableCodeReached)
    ));
}

fn check_never_paths(body: &str, expected: [(Option<i32>, &[i32]); 2]) {
    check_never_paths_with_definitions("", body, expected);
}

fn check_never_paths_with_definitions(
    definitions: &str,
    body: &str,
    expected: [(Option<i32>, &[i32]); 2],
) {
    use wasmi::{core::TrapCode, Caller, Engine, Linker, Module, Store};

    let bytes = harness::compile_src(&format!(
        r#"#target core
#entry main
#no_prelude
#import "core/traits/copy/primitive" as *
#extern "env" "visit" fn visit %impure fn i32 i32
fn take %fn i32 fn i32 fn i32 i32 \a\b\c:
    a
{definitions}
fn main %impure fn bool i32 \flag:
{body}"#
    ));
    let engine = Engine::default();
    let mut store = Store::new(&engine, Vec::<i32>::new());
    let module = Module::new(&engine, &bytes[..]).unwrap();
    let mut linker = Linker::new(&engine);
    linker
        .func_wrap("env", "visit", |mut caller: Caller<'_, Vec<i32>>, x: i32| {
            caller.data_mut().push(x);
            x
        })
        .unwrap();
    let instance = linker
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    let main = instance.get_typed_func::<i32, i32>(&store, "main").unwrap();
    for (flag, (value, calls)) in expected.into_iter().enumerate() {
        store.data_mut().clear();
        let actual = main.call(&mut store, flag as i32);
        match value {
            Some(result) => assert_eq!(actual.unwrap(), result),
            None => assert!(matches!(
                actual.unwrap_err().trap_code(),
                Some(TrapCode::UnreachableCodeReached)
            )),
        }
        assert_eq!(store.data(), calls);
    }
}

#[test]
fn declared_never_calls_diverge_in_value_contexts() {
    let definitions = r#"fn stop %fn i32 never \_:
    #intrinsic "unreachable"
fn invoke %fn fn i32 never fn i32 i32 \callback\n:
    callback n
fn forward %fn i32 never \n:
    stop n;
"#;
    for expression in [
        "stop 1",
        "%i32 stop 2",
        "stop if flag 3 4",
        "invoke @stop 5",
        "forward 6",
    ] {
        let body = format!(
            "    if:\n        flag\n        then:\n            {expression}\n        else:\n            visit 9\n"
        );
        check_never_paths_with_definitions(
            definitions,
            &body,
            [(Some(9), &[9]), (None, &[])],
        );
    }
    check_never_paths_with_definitions(
        definitions,
        "    take visit 6 stop 2 visit 7\n",
        [(None, &[6]), (None, &[6])],
    );
}

#[test]
fn diverging_body_preserves_the_declared_aggregate_result() {
    let definitions = r#"enum Fetch<.T>:
    Hit %.T
    Miss
fn blocked %fn void Fetch i32 \void:
    #intrinsic "unreachable"
fn choose %fn bool fn fn void Fetch i32 Fetch i32 \flag\read:
    if flag read Fetch::Hit 42
"#;
    for (binding, expression) in [
        ("", "if flag blocked Fetch::Hit 42"),
        ("", "choose flag @blocked"),
        (
            "    let mut callback %fn void Fetch i32 @blocked\n",
            "choose flag callback",
        ),
    ] {
        let body = format!(
            "{binding}    match {expression}:\n        Fetch::Hit value: visit value\n        Fetch::Miss: 0\n"
        );
        check_never_paths_with_definitions(definitions, &body, [(Some(42), &[42]), (None, &[])]);
    }

    check_never_paths_with_definitions(
        r#"struct Field<.T>:
    value %.T
fn blocked %fn void Field i32 \void:
    #intrinsic "unreachable"
"#,
        "    let _ if flag blocked Field 7\n    visit 42\n",
        [(Some(42), &[42]), (None, &[])],
    );
}

#[test]
fn never_entry_uses_an_empty_wasm_result_and_traps() {
    use wasmi::{core::TrapCode, Engine, Linker, Module, Store};
    let bytes = harness::compile_src(
        r#"#target core
#entry main
#no_prelude
fn main %fn void never \void:
    #intrinsic "unreachable"
"#,
    );
    let engine = Engine::default();
    let mut store = Store::new(&engine, ());
    let module = Module::new(&engine, &bytes[..]).unwrap();
    let instance = Linker::new(&engine)
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    let main = instance.get_typed_func::<(), ()>(&store, "main").unwrap();
    assert!(matches!(
        main.call(&mut store, ()).unwrap_err().trap_code(),
        Some(TrapCode::UnreachableCodeReached)
    ));
}

#[test]
fn nested_never_match_preserves_the_returning_path() {
    check_never_paths(
        r#"    if:
        flag
        then:
            match flag:
                true:
                    visit 4;
                    #intrinsic "unreachable"
                _:
                    visit 5;
                    #intrinsic "unreachable"
        else:
            visit 3
"#,
        [(Some(3), &[3]), (None, &[4])],
    );
}

#[test]
fn never_argument_evaluates_only_preceding_arguments_and_the_selected_arm() {
    check_never_paths(
        r#"    take:
        visit 6
        if:
            flag
            then:
                visit 2;
                #intrinsic "unreachable"
            else:
                visit 3;
                #intrinsic "unreachable"
        visit 7
"#,
        [(None, &[6, 3]), (None, &[6, 2])],
    );
}

#[test]
fn all_never_match_arms_do_not_read_a_result() {
    check_never_paths(
        r#"    match flag:
        true:
            visit 4;
            #intrinsic "unreachable"
        _:
            visit 5;
            #intrinsic "unreachable"
"#,
        [(None, &[5]), (None, &[4])],
    );
}

//! 走査の呼び出し位置と外部入力の呼び出し位置を同じ定義で照合する。

mod harness;

use nepl_core::compiler::prepare_module_for_codegen_with_source_map;
use nepl_core::hir::{FuncRef, HirBody, HirExpr, HirExprKind as Expr, HirModule};
use nepl_core::loader::Loader;
use nepl_core::{BuildProfile, CompileOptions, CompileTarget};
use std::path::Path;
use wasmi::{Caller, Engine, Linker, Module, Store};

const SOURCE: &str = include_str!("fixtures/index_range.nepl");

fn prepare(source: &str, target: CompileTarget, profile: BuildProfile) -> HirModule {
    let mut loader = Loader::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../stdlib"));
    let loaded = loader
        .load_inline("index_range.nepl".into(), source.into())
        .unwrap();
    prepare_module_for_codegen_with_source_map(
        &loaded.module,
        target,
        profile,
        Some(&loaded.source_map),
    )
    .unwrap()
    .hir_module
}

fn calls(expr: &HirExpr, target: &str) -> bool {
    match &expr.kind {
        Expr::Call { callee, args } => {
            matches!(callee, FuncRef::User(symbol, ..) if symbol == target)
                || args.iter().any(|arg| calls(arg, target))
        }
        Expr::Let { value, .. } | Expr::Set { value, .. } => calls(value, target),
        Expr::Block(block) => block.lines.iter().any(|item| calls(&item.expr, target)),
        Expr::While { cond, body } => calls(cond, target) || calls(body, target),
        Expr::If {
            cond,
            then_branch,
            else_branch,
        } => calls(cond, target) || calls(then_branch, target) || calls(else_branch, target),
        Expr::Match { scrutinee, arms } => {
            calls(scrutinee, target) || arms.iter().any(|arm| calls(&arm.body, target))
        }
        _ => false,
    }
}

fn calls_relay(module: &HirModule, caller: &str) -> bool {
    let find = |name: &str| {
        module
            .functions
            .iter()
            .find(|f| f.origin_name == name)
            .unwrap()
    };
    let HirBody::Block(block) = &find(caller).body else {
        panic!("missing body")
    };
    block
        .lines
        .iter()
        .any(|line| calls(&line.expr, &find("relay").name))
}

#[test]
fn only_the_proven_call_loses_its_guards() {
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let source = if target == CompileTarget::Llvm {
            SOURCE.replace("#target core", "#target llvm")
        } else {
            SOURCE.to_owned()
        };
        let debug = prepare(&source, target, BuildProfile::Debug);
        assert!(calls_relay(&debug, "scan"));
        let release = prepare(&source, target, BuildProfile::Release);
        assert!(!calls_relay(&release, "scan"), "{target:?}");
        for caller in ["run", "shrink", "other", "escaped", "inclusive"] {
            assert!(calls_relay(&release, caller), "{target:?} {caller}");
        }
    }
}

#[test]
fn an_unproved_step_or_an_observable_expression_keeps_the_call() {
    let original = SOURCE.replace("\r\n", "\n");
    for (old, new) in [
        ("let mut i 0", "let mut i -1"),
        ("set i add i 1", "set i add i 2"),
        ("set total add total relay", "set i sub i 1\n            set total add total relay"),
        ("    checked limit index\n", "    let prior checked limit index\n    checked limit index\n"),
        ("    checked limit index\n", "    relay limit index\n"),
        ("    checked limit index\n", "    let mut x 0\n    while cmp::lt index limit:\n        do: set x add x 1\n    checked limit index\n"),
        ("    checked limit index\n", "    if cmp::lt index 0:\n        then:\n            #intrinsic \"unreachable\"\n        else: checked limit index\n"),
    ] {
        let source = original.replacen(old, new, 1);
        assert_ne!(source, original);
        let module = prepare(&source, CompileTarget::Wasm, BuildProfile::Release);
        assert!(calls_relay(&module, "scan"), "{new}");
    }
}

#[test]
fn arguments_are_evaluated_once_in_order_until_a_trap() {
    let source = r#"#entry run
#target wasm
#no_prelude
#import "core/math/i32/arith" as { add, div_s }
#import "core/math/i32/compare" as cmp
#extern "env" "observe" fn observe %impure fn i32 i32

fn checked %fn i32 fn i32 i32 \limit\index:
    if cmp::lt index 0:
        then: -1
        else if cmp::ge index limit:
            then: -1
            else: add index 1

pub fn run %impure fn i32 i32 \limit:
    let mut total 0
    let mut i 0
    while cmp::lt i limit:
        do:
            set total add total checked observe limit observe i
            set i add i 1
    total
"#;
    for trap in [false, true] {
        let input = if trap {
            source.replace("observe i\n", "observe div_s 1 i\n")
        } else {
            source.to_owned()
        };
        let bytes = harness::compile_src_with_options(
            &input,
            CompileOptions {
                target: Some(CompileTarget::Wasm),
                profile: Some(BuildProfile::Release),
                ..Default::default()
            },
        );
        let engine = Engine::default();
        let module = Module::new(&engine, &bytes[..]).unwrap();
        let mut store = Store::new(&engine, Vec::<i32>::new());
        let mut linker = Linker::new(&engine);
        linker
            .func_wrap(
                "env",
                "observe",
                |mut caller: Caller<'_, Vec<i32>>, value: i32| {
                    caller.data_mut().push(value);
                    value
                },
            )
            .unwrap();
        let instance = linker
            .instantiate(&mut store, &module)
            .unwrap()
            .start(&mut store)
            .unwrap();
        let run = instance.get_typed_func::<i32, i32>(&store, "main").unwrap();
        assert_eq!(run.call(&mut store, 0).unwrap(), 0);
        assert!(store.data().is_empty());
        let result = run.call(&mut store, 3);
        if trap {
            assert!(result.is_err());
            assert_eq!(store.data().as_slice(), &[3]);
        } else {
            assert_eq!(result.unwrap(), 6);
            assert_eq!(store.data().as_slice(), &[3, 0, 3, 1, 3, 2]);
        }
    }
}

#[test]
fn runtime_observes_the_current_length_and_the_original_signed_index() {
    let bytes = harness::compile_src_with_options(
        SOURCE,
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            profile: Some(BuildProfile::Release),
            ..Default::default()
        },
    );
    let engine = Engine::default();
    let module = Module::new(&engine, &bytes[..]).unwrap();
    let mut store = Store::new(&engine, ());
    let instance = Linker::new(&engine)
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    let run = instance
        .get_typed_func::<(i32, i32, i32), i32>(&store, "main")
        .unwrap();
    for n in [0, 1, 2, 3, 5, 4096] {
        let sum = n * (n + 1) / 2;
        let half = n / 2;
        for (mode, expected) in [
            (0, sum),
            (2, half * (half + 1) / 2 - n % 2),
            (3, if n == 0 { 0 } else { sum - n - 1 }),
            (4, -1),
            (6, sum - 1),
        ] {
            assert_eq!(run.call(&mut store, (mode, n, 0)).unwrap(), expected);
        }
        for i in [i32::MIN, -1, 0, n - 1, n, i32::MAX] {
            for (mode, index) in [(1, i), (5, i.wrapping_add(1))] {
                let expected = if (0..n).contains(&index) {
                    index + 1
                } else {
                    -1
                };
                assert_eq!(run.call(&mut store, (mode, n, i)).unwrap(), expected);
            }
        }
    }
}

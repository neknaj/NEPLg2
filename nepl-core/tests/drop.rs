use nepl_core::diagnostic::Diagnostic;
use nepl_core::diagnostic_codes::{DiagnosticCode, TypeDiagnosticCode};
use nepl_core::loader::Loader;
use nepl_core::{compile_module_with_source_map, CompileOptions, CompileTarget};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use wasmi::{Engine, Linker, Module, Store};

mod harness;

fn stdlib_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("stdlib")
}

fn compile_drop_test(source: &str) -> Result<Vec<u8>, Vec<Diagnostic>> {
    let mut loader = Loader::new(stdlib_root());
    let loaded = loader
        .load_inline(PathBuf::from("drop_test.nepl"), source.to_string())
        .expect("load");
    match compile_module_with_source_map(
        loaded.module,
        Some(&loaded.source_map),
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            verbose: false,
            profile: None,
            test_mode: false,
        },
    ) {
        Ok(artifact) => Ok(artifact.wasm),
        Err(nepl_core::error::CoreError::Diagnostics(ds)) => Err(ds),
        Err(other) => panic!("unexpected compile error: {other:?}"),
    }
}

fn run_drop_trace(source: &str) -> Vec<i32> {
    let wasm = harness::compile_src_with_options(
        source,
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            verbose: false,
            profile: None,
            test_mode: false,
        },
    );
    let engine = Engine::default();
    let module = Module::new(&engine, &*wasm).expect("module");
    let trace = Arc::new(Mutex::new(Vec::<i32>::new()));
    let mut linker = Linker::new(&engine);
    let host_trace = Arc::clone(&trace);
    linker
        .func_wrap("env", "tick", move |value: i32| {
            host_trace.lock().unwrap().push(value);
        })
        .unwrap();
    let mut store = Store::new(&engine, ());
    let instance = linker
        .instantiate(&mut store, &module)
        .and_then(|pre| pre.start(&mut store))
        .expect("instantiate");
    if let Ok(main) = instance.get_typed_func::<(), i32>(&store, "main") {
        let _ = main.call(&mut store, ()).expect("call");
    } else if let Ok(main) = instance.get_typed_func::<(), ()>(&store, "main") {
        main.call(&mut store, ()).expect("call");
    } else {
        panic!("main not found");
    }
    let out = trace.lock().unwrap().clone();
    out
}

#[test]
fn drop_capability_parses_and_compiles() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *

struct Guard:
    id <i32>

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        unit

fn main %fn void i32 \void:
    let g %Guard Guard 1;
    0
"#;
    let artifact = compile_drop_test(source).expect("drop trait should compile");
    assert!(!artifact.is_empty(), "generated wasm should not be empty");
}

#[test]
fn drop_capability_requires_method_named_drop() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude

trait DropLike:
    #capability drop
    fn release %impure fn &Self unit \self:
        unit

struct Guard:
    id <i32>

impl DropLike for Guard:
    fn release %impure fn &Guard unit \self:
        unit

fn main %fn void i32 \void:
    let g %Guard Guard 1;
    0
"#;
    compile_drop_err_has_type_code(source, TypeDiagnosticCode::TraitDropMethodMissing);
}

#[test]
fn drop_impl_rejects_copy_primitive_target() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude

trait Clone:
    #capability clone
    fn clone %fn &Self Self \x:
        *x

trait Copy:
    #capability copy
    fn copy_mark %fn Self Self \x:
        x

trait Drop:
    #capability drop
    fn drop %impure fn &Self unit \self:
        unit

impl Clone for i32:
    fn clone %fn &i32 i32 \x:
        *x

impl Copy for i32:
    fn copy_mark %fn i32 i32 \x:
        x

impl Drop for i32:
    fn drop %impure fn &i32 unit \self:
        unit

fn main %fn void i32 \void:
    0
"#;
    compile_drop_err_has_type_code(source, TypeDiagnosticCode::DropImplTargetCopy);
}

#[test]
fn drop_impl_rejects_copy_impl_declared_before_drop() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude

trait Clone:
    #capability clone
    fn clone %fn &Self Self \x:
        *x

trait Copy:
    #capability copy
    fn copy_mark %fn Self Self \x:
        x

trait Drop:
    #capability drop
    fn drop %impure fn &Self unit \self:
        unit

struct Guard:
    value <i32>

impl Clone for Guard:
    fn clone %fn &Guard Guard \x:
        *x

impl Copy for Guard:
    fn copy_mark %fn Guard Guard \x:
        x

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        unit

fn main %fn void i32 \void:
    0
"#;
    compile_drop_err_has_type_code(source, TypeDiagnosticCode::DropImplTargetCopy);
}

#[test]
fn drop_impl_rejects_copy_impl_declared_after_drop() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude

trait Clone:
    #capability clone
    fn clone %fn &Self Self \x:
        *x

trait Copy:
    #capability copy
    fn copy_mark %fn Self Self \x:
        x

trait Drop:
    #capability drop
    fn drop %impure fn &Self unit \self:
        unit

struct Guard:
    value <i32>

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        unit

impl Clone for Guard:
    fn clone %fn &Guard Guard \x:
        *x

impl Copy for Guard:
    fn copy_mark %fn Guard Guard \x:
        x

fn main %fn void i32 \void:
    0
"#;
    compile_drop_err_has_type_code(source, TypeDiagnosticCode::DropImplTargetCopy);
}

#[test]
fn drop_impl_rejects_generic_target_overlapping_copy_impl() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude

trait Clone:
    #capability clone
    fn clone %fn &Self Self \x:
        *x

trait Copy:
    #capability copy
    fn copy_mark %fn Self Self \x:
        x

trait Drop:
    #capability drop
    fn drop %impure fn &Self unit \self:
        unit

impl Clone for i32:
    fn clone %fn &i32 i32 \x:
        *x

impl Copy for i32:
    fn copy_mark %fn i32 i32 \x:
        x

impl<.T> Drop for .T:
    fn drop %impure fn &.T unit \self:
        unit

fn main %fn void i32 \void:
    0
"#;
    compile_drop_err_has_type_code(source, TypeDiagnosticCode::DropImplTargetCopy);
}

#[test]
fn recursive_drop_capability_impl_does_not_prove_itself() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude

trait Drop:
    #capability drop
    fn drop %impure fn &Self unit \self:
        unit

struct Payload:
    value <i32>

impl<.T: Drop> Drop for .T:
    fn drop %impure fn &.T unit \self:
        unit

fn requires_drop <.T: Drop> %fn .T i32 \_value:
    1

fn main %fn void i32 \void:
    let payload %Payload Payload 1
    requires_drop payload
"#;
    compile_drop_err_has_type_code(source, TypeDiagnosticCode::TraitBoundUnsatisfied);
}

#[test]
fn auto_drop_runs_at_scope_end() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard:
    dummy <i32>

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        tick 7;
        unit

fn main %fn void i32 \void:
    let g %Guard Guard 0;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![7]);
}

fn compile_drop_err_has_type_code(source: &str, code: TypeDiagnosticCode) {
    let diagnostics = compile_drop_test(source).expect_err("expected diagnostics");
    assert!(
        diagnostics
            .iter()
            .any(|diag| diag.code == DiagnosticCode::Type(code)),
        "missing {:?} in diagnostics: {:?}",
        code,
        diagnostics
    );
}

#[test]
fn auto_drop_runs_for_function_parameters() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard:
    dummy <i32>

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        tick 11;
        unit

fn consume %impure fn Guard unit \g:
    unit

fn main %impure fn void i32 \void:
    consume Guard 0;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![11]);
}

#[test]
fn explicit_drop_trait_call_runs_once_and_suppresses_auto_drop() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard:
    dummy <i32>

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        tick 13;
        unit

fn main %impure fn void i32 \void:
    let g %Guard Guard 0;
    Drop::drop &g;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![13]);
}

#[test]
fn moved_function_parameter_is_not_dropped_twice() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard:
    dummy <i32>

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        tick 12;
        unit

fn forward %impure fn Guard Guard \g:
    g

fn main %impure fn void i32 \void:
    let kept %Guard forward Guard 0;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![12]);
}

#[test]
fn enum_payload_auto_drop_runs_for_active_variant() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard:
    dummy <i32>

enum MaybeGuard:
    Some <Guard>
    None

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        tick 21;
        unit

fn main %fn void i32 \void:
    let v %MaybeGuard MaybeGuard::Some Guard 0;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![21]);
}

#[test]
fn enum_payload_auto_drop_skips_inactive_variant() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard:
    dummy <i32>

enum MaybeGuard:
    Some <Guard>
    None

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        tick 22;
        unit

fn main %fn void i32 \void:
    let v %MaybeGuard MaybeGuard::None;
    0
"#;
    assert_eq!(run_drop_trace(source), Vec::<i32>::new());
}

#[test]
fn struct_field_enum_payload_auto_drop_runs() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard:
    dummy <i32>

enum MaybeGuard:
    Some <Guard>
    None

struct Holder:
    item <MaybeGuard>

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        tick 25;
        unit

fn main %fn void i32 \void:
    let h %Holder Holder MaybeGuard::Some Guard 0;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![25]);
}

#[test]
fn generic_result_enum_payload_auto_drop_uses_applied_type() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/copy" as *
#import "core/result" as *
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard:
    dummy <i32>

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        tick 23;
        unit

fn main %fn void i32 \void:
    let r %Result Guard str Result::Ok Guard 0;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![23]);
}

#[test]
fn moved_enum_payload_is_not_auto_dropped_twice() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard:
    dummy <i32>

enum MaybeGuard:
    Some <Guard>
    None

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        tick 24;
        unit

fn main %fn void i32 \void:
    let v %MaybeGuard MaybeGuard::Some Guard 0;
    let kept %Guard match v:
        MaybeGuard::Some g:
            g
        MaybeGuard::None:
            Guard 1
    0
"#;
    assert_eq!(run_drop_trace(source), vec![24]);
}

#[test]
fn auto_drop_uses_lifo_order_in_nested_scope() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct OuterGuard:
    dummy <i32>
struct InnerAGuard:
    dummy <i32>
struct InnerBGuard:
    dummy <i32>

impl Drop for OuterGuard:
    fn drop %impure fn &OuterGuard unit \self:
        tick 1;
        unit

impl Drop for InnerAGuard:
    fn drop %impure fn &InnerAGuard unit \self:
        tick 2;
        unit

impl Drop for InnerBGuard:
    fn drop %impure fn &InnerBGuard unit \self:
        tick 3;
        unit

fn main %fn void i32 \void:
    let outer %OuterGuard OuterGuard 0;
    let _ %i32 if true:
        then:
            let inner_a %InnerAGuard InnerAGuard 0;
            let inner_b %InnerBGuard InnerBGuard 0;
            1
        else:
            0
    0
"#;
    assert_eq!(run_drop_trace(source), vec![3, 2, 1]);
}

#[test]
fn auto_drop_plain_struct_drops_droppable_fields() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard:
    dummy <i32>
struct PlainBox:
    guard <Guard>

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        tick 7;
        unit

fn main %fn void i32 \void:
    let plain %PlainBox PlainBox Guard 0;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![7]);
}

#[test]
fn auto_drop_partially_moved_struct_drops_remaining_fields() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/field" as field
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct GuardA:
    dummy <i32>
struct GuardB:
    dummy <i32>
struct Pair:
    left <GuardA>
    right <GuardB>

impl Drop for GuardA:
    fn drop %impure fn &GuardA unit \self:
        tick 1;
        unit

impl Drop for GuardB:
    fn drop %impure fn &GuardB unit \self:
        tick 2;
        unit

impl Drop for Pair:
    fn drop %impure fn &Pair unit \self:
        tick 9;
        unit

fn main %fn void i32 \void:
    let p %Pair Pair GuardA 0 GuardB 0;
    let left %GuardA field::get p "left";
    0
"#;
    assert_eq!(run_drop_trace(source), vec![1, 2]);
}

#[test]
fn assignment_overwrite_drops_remaining_fields_after_partial_move() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/field" as field
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct GuardA:
    dummy <i32>
struct GuardB:
    dummy <i32>
struct Pair:
    left <GuardA>
    right <GuardB>

impl Drop for GuardA:
    fn drop %impure fn &GuardA unit \self:
        tick 1;
        unit

impl Drop for GuardB:
    fn drop %impure fn &GuardB unit \self:
        tick 2;
        unit

fn main %fn void i32 \void:
    let mut p %Pair Pair GuardA 0 GuardB 0;
    let left %GuardA field::get p "left";
    set p Pair GuardA 1 GuardB 1;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![2, 1, 1, 2]);
}

#[test]
fn auto_drop_copy_field_read_keeps_struct_owner_alive() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/field" as field
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard:
    dummy <i32>
struct Boxed:
    count <i32>
    guard <Guard>

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        tick 3;
        unit

fn main %fn void i32 \void:
    let boxed %Boxed Boxed 7 Guard 0;
    let count %i32 field::get boxed "count";
    count
"#;
    assert_eq!(run_drop_trace(source), vec![3]);
}

#[test]
fn auto_drop_only_runs_taken_branch_locals() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct TrueGuard:
    dummy <i32>
struct FalseGuard:
    dummy <i32>

impl Drop for TrueGuard:
    fn drop %impure fn &TrueGuard unit \self:
        tick 10;
        unit

impl Drop for FalseGuard:
    fn drop %impure fn &FalseGuard unit \self:
        tick 20;
        unit

fn main %fn void i32 \void:
    let flag %bool true;
    let _ %i32 if flag:
        then:
            let g %TrueGuard TrueGuard 0;
            1
        else:
            let h %FalseGuard FalseGuard 0;
            2
    0
"#;
    assert_eq!(run_drop_trace(source), vec![10]);
}

#[test]
fn auto_drop_handles_shadowing_as_distinct_bindings() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct OuterGuard:
    dummy <i32>
struct InnerGuard:
    dummy <i32>

impl Drop for OuterGuard:
    fn drop %impure fn &OuterGuard unit \self:
        tick 1;
        unit

impl Drop for InnerGuard:
    fn drop %impure fn &InnerGuard unit \self:
        tick 2;
        unit

fn main %fn void i32 \void:
    let g %OuterGuard OuterGuard 0;
    let _ %i32 if true:
        then:
            let g %InnerGuard InnerGuard 0;
            1
        else:
            0
    0
"#;
    assert_eq!(run_drop_trace(source), vec![2, 1]);
}

#[test]
fn conditionally_moved_value_does_not_force_drop_error() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *

struct Guard:
    id <i32>

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        unit

fn consume %impure fn Guard unit \g:
    unit

fn main %impure fn void i32 \void:
    let flag %bool true;
    let g %Guard Guard 1;
    if flag:
        then:
            consume g;
            1
        else:
            0
    0
"#;
    compile_drop_test(source).expect("conditional move should not trigger auto-drop diagnostics");
}

#[test]
fn drop_trait_requires_loader_visible_stdlib() {
    let source = r#"
#target wasm
#indent 4
#entry main
#no_prelude
#import "core/traits/drop" as *

struct Guard:
    id <i32>

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        unit

fn main %fn void i32 \void:
    let g %Guard Guard 9;
    0
"#;
    let artifact = compile_drop_test(source).expect("loader-based compile should resolve Drop");
    assert!(!artifact.is_empty(), "generated wasm should not be empty");
}

#[test]
fn implicit_drop_keeps_transitive_and_nested_cleanup_calls() {
    let source = r#"
#target wasm
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Inner:
    dummy %i32
struct Outer:
    dummy %i32

fn write_trace %impure fn i32 unit \n:
    tick n

fn release_outer %impure fn void unit \void:
    let inner Inner 0;
    write_trace 1

impl Drop for Inner:
    fn drop %impure fn &Inner unit \self:
        write_trace 2

impl Drop for Outer:
    fn drop %impure fn &Outer unit \self:
        release_outer

fn main %impure fn void i32 \void:
    let original Outer 0;
    let moved original;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![1, 2]);
}

#[test]
fn implicit_drop_keeps_generic_helpers_for_nested_enum_payloads() {
    let source = r#"
#target wasm
#entry main
#no_prelude
#import "core/traits/drop" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard:
    dummy %i32
enum State:
    Ready %Guard
    Empty
struct Container:
    state %State

fn forward <.T> %fn .T .T \x:
    x

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        tick forward 23

fn consume %impure fn Container unit \input:
    unit

fn main %impure fn void i32 \void:
    consume Container State::Ready Guard 0;
    consume Container State::Empty;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![23]);
}

#[test]
fn implicit_drop_validates_only_reachable_destructor_helpers() {
    let source = r#"
#target wasm
#entry main
#no_prelude
#import "core/traits/drop" as *

struct Token:
    dummy %i32
struct Guard:
    dummy %i32

fn consume %fn Token unit \input:
    unit

fn cleanup %fn void unit \void:
    let t Token 0
    consume t;
    consume t

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        cleanup

fn main %impure fn void i32 \void:
    let g Guard 0;
    0
"#;
    let errors = compile_drop_test(source).expect_err("drop helper must pass resource checks");
    assert!(
        errors
            .iter()
            .any(|diag| diag.code.as_str() == "resource.cell.moved"),
        "{errors:?}"
    );
    let unused = source.replace("    let g Guard 0;", "");
    compile_drop_test(&unused).expect("unused drop helper must stay unreachable");
}

#[test]
fn explicit_drop_for_generic_owner_runs_once() {
    let source = r#"
#target wasm
#entry main
#no_prelude
#import "core/traits/drop" as *
#import "core/traits/copy/primitive" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard <.T>:
    value %.T

impl<.T: Copy> Drop for Guard<.T>:
    fn drop %impure fn &Guard .T unit \self:
        tick 37

fn main %impure fn void i32 \void:
    let g %Guard i32 Guard 42;
    Drop::drop &g;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![37]);
}

#[test]
fn ordinary_function_named_drop_does_not_suppress_cleanup() {
    let source = r#"
#target wasm
#entry main
#no_prelude
#import "core/traits/drop" as *
#import "core/traits/copy/primitive" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard <.T>:
    value %.T

fn drop %impure fn &Guard i32 unit \argument:
    tick 1

impl<.T: Copy> Drop for Guard<.T>:
    fn drop %impure fn &Guard .T unit \self:
        tick 2

fn main %impure fn void i32 \void:
    let g %Guard i32 Guard 42;
    drop &g;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![1, 2]);
}

#[test]
fn generic_destructor_preserves_implicit_cleanup_of_its_own_locals() {
    let source = r#"
#target wasm
#entry main
#no_prelude
#import "core/traits/drop" as *
#import "core/traits/copy/primitive" as *
#extern "env" "tick" fn tick %impure fn i32 unit

struct Guard <.T>:
    value %.T
struct Nested:
    n %i32

impl Drop for Nested:
    fn drop %impure fn &Nested unit \self:
        tick 99

impl<.T: Copy> Drop for Guard<.T>:
    fn drop %impure fn &Guard .T unit \self:
        let nested Nested 1;
        tick 37

fn main %impure fn void i32 \void:
    let g %Guard i32 Guard 42;
    0
"#;
    assert_eq!(run_drop_trace(source), vec![37, 99]);
}

#[test]
fn explicit_drop_rejects_borrowed_aliases_and_temporaries() {
    let source = r#"
#target wasm
#entry main
#no_prelude
#import "core/traits/drop" as *
#import "core/traits/copy/primitive" as *

struct Guard:
    value %i32

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        unit

fn main %impure fn void i32 \void:
    let mut g Guard 42;
    BODY
    0
"#;
    for body in [
        "let r &g\n    Drop::drop r;",
        "let r &mut g\n    Drop::drop r;",
        "let r &g\n    let second r\n    second |> Drop::drop;",
        "let r &g\n    Drop::drop &*r;",
        "Drop::drop &Guard 5;",
    ] {
        let source = source.replace("BODY", body);
        let errors = compile_drop_test(&source).expect_err("the receiver must identify the owner");
        assert_eq!(errors.len(), 1, "{errors:?}");
        let error = &errors[0];
        assert_eq!(
            error.code,
            DiagnosticCode::Type(TypeDiagnosticCode::DropRequiresOwner)
        );
        let span = error.primary.span;
        let argument = &source[span.start as usize..span.end as usize];
        assert!(
            matches!(argument, "r" | "second" | "&*r" | "Guard"),
            "{argument}"
        );
        if matches!(argument, "r" | "second") {
            assert_eq!(error.secondary.len(), 1);
            let origin = error.secondary[0].span;
            assert_eq!(
                &source[origin.start as usize..origin.end as usize],
                argument
            );
        }
        assert!(error
            .helps
            .iter()
            .any(|help| help.contains("Drop::drop &value")));
    }
    compile_drop_test(&source.replace("BODY", "&g |> Drop::drop;"))
        .expect("a direct reference to the owner can be piped");
}

#[test]
fn explicit_drop_rejects_forwarding_a_borrowed_parameter() {
    let source = r#"
#target wasm
#entry main
#no_prelude
#import "core/traits/drop" as *

struct Guard:
    value %i32
impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        unit

fn close %impure fn &Guard unit \guard:
    Drop::drop guard

fn main %impure fn void i32 \void:
    let g Guard 42;
    close &g;
    0
"#;
    compile_drop_err_has_type_code(source, TypeDiagnosticCode::DropRequiresOwner);
}

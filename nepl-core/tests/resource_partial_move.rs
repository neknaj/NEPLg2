//! 分岐の合流時に、親の直接の移動と一部のフィールドの移動を区別する。
mod harness;

use nepl_core::diagnostic_codes::{
    DiagnosticCode, ResourceCellDiagnosticCode as Cell, ResourceDiagnosticCode,
};
use nepl_core::error::CoreError;
use nepl_core::loader::Loader;
use nepl_core::{compile_module_with_source_map, CompileOptions, CompileTarget};
use std::path::PathBuf;

const PAIR: &str = r#"#entry main
#target core
#no_prelude
#import "core/field" as field

struct Token:
    value %i32

struct Pair:
    left %Token
    right %Token

fn consume %fn Token unit \token:
    unit

fn consume_pair %fn Pair unit \pair:
    unit

fn inspect %fn &Pair i32 \pair:
    0

fn value %fn Token i32 \token:
    token.value

"#;

fn branch(yes: &str, no: &str, query: &str) -> String {
    format!(
        r#"{PAIR}fn probe %fn Pair fn bool i32 \pair\flag:
    if flag:
        then: {yes}
        else: {no}
    {query}

fn main %fn void i32 \void:
    let _ probe Pair Token 1 Token 42 true
    probe Pair Token 1 Token 42 false
"#
    )
}

fn check_error(source: &str, code: Cell, usage: &str) {
    check_error_at(PathBuf::from("partial_move.nepl"), source, code, usage);
}

fn stdlib_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../stdlib")
}

fn check_error_at(path: PathBuf, source: &str, code: Cell, usage: &str) {
    let mut loader = Loader::new(stdlib_root());
    let loaded = loader.load_inline(path, source.to_string()).expect("load");
    let result = compile_module_with_source_map(
        loaded.module,
        Some(&loaded.source_map),
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            verbose: false,
            profile: None,
            test_mode: false,
        },
    );
    let Err(CoreError::Diagnostics(errors)) = result else {
        panic!("expected {code:?} at {usage}\n{source}");
    };
    assert_eq!(errors.len(), 1, "{errors:#?}\n{source}");
    let error = &errors[0];
    assert_eq!(
        error.code,
        DiagnosticCode::Resource(ResourceDiagnosticCode::Cell(code)),
        "{errors:#?}\n{source}"
    );
    let span = error.primary.span;
    assert_eq!(&source[span.start as usize..span.end as usize], usage);
}

const LEFT: &str = r#"consume field::get pair "left""#;
const RIGHT: &str = r#"value field::get pair "right""#;

#[test]
fn moving_one_field_in_some_or_all_arms_leaves_the_sibling_available() {
    for (yes, no) in [(LEFT, "unit"), ("unit", LEFT), (LEFT, LEFT)] {
        assert_eq!(harness::run_main_i32(&branch(yes, no, RIGHT)), 42);
    }
    assert_eq!(
        harness::run_main_i32(&branch("unit", "unit", "inspect &pair")),
        0
    );
}

#[test]
fn moving_one_field_still_blocks_that_field_and_the_whole_pair() {
    for (no, code) in [("unit", Cell::PossiblyMoved), (LEFT, Cell::Moved)] {
        let field = r#"field::get pair "left""#;
        check_error(&branch(LEFT, no, &format!("value {field}")), code, field);
        check_error(&branch(LEFT, no, "inspect &pair"), code, "&pair");
    }
}

#[test]
fn moving_the_whole_pair_blocks_both_fields() {
    let whole = "consume_pair pair";
    for (no, code) in [("unit", Cell::PossiblyMoved), (whole, Cell::Moved)] {
        for name in ["left", "right"] {
            let field = format!(r#"field::get pair "{name}""#);
            check_error(&branch(whole, no, &format!("value {field}")), code, &field);
        }
    }
}

#[test]
fn both_arms_move_left_and_scope_exit_drops_only_the_remaining_field() {
    use wasmi::{Caller, Engine, Linker, Module, Store};

    let source = r#"#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/traits/drop" as *
#extern "test" "release" fn release %impure fn i32 unit

struct Guard:
    id %i32

struct Pair:
    left %Guard
    right %Guard

impl Drop for Guard:
    fn drop %impure fn &Guard unit \self:
        release *field::get_ref self "id"

impl Drop for Pair:
    fn drop %impure fn &Pair unit \self:
        release 99

fn probe %impure fn bool unit \flag:
    let pair Pair Guard 1 Guard 2
    let taken if flag:
        then: field::get pair "left"
        else: field::get pair "left"
    unit

fn main %impure fn void i32 \void:
    probe true
    probe false
    0
"#;
    let engine = Engine::default();
    let wasm = harness::compile_src(source);
    let module = Module::new(&engine, &*wasm).unwrap();
    let mut linker = Linker::new(&engine);
    linker
        .func_wrap(
            "test",
            "release",
            |mut caller: Caller<'_, Vec<i32>>, id: i32| {
                caller.data_mut().push(id);
            },
        )
        .unwrap();
    let mut store = Store::new(&engine, Vec::new());
    let instance = linker
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    let main = instance.get_typed_func::<(), i32>(&store, "main").unwrap();
    assert_eq!(main.call(&mut store, ()).unwrap(), 0);
    assert_eq!(store.data(), &[1, 2, 1, 2]);
}

#[test]
fn an_inner_conditional_does_not_move_the_other_field_of_a_result_owner() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/result" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }

struct Bundle:
    buffers %Result Vec i32 i32
    branches %Vec i32

fn next %impure fn Bundle Bundle \state:
    let data match field::get state "buffers":
        Result::Err error: Result::Err error
        Result::Ok values:
            let _ if true 0 1
            Result::Ok values
    Bundle data field::get state "branches"

fn main %impure fn void i32 \void:
    let fields Bundle Result::Ok v::empty v::empty
    let pair next fields
    v::free field::get pair "branches"
    v::free unwrap_ok field::get pair "buffers"
    42
"#;
    assert_eq!(harness::run_main_i32(source), 42);
}

#[test]
fn a_join_preserves_uninitialized_storage() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *

struct Token:
    value %i32

fn consume %fn Token unit \token:
    unit

fn probe %impure fn bool i32 \flag:
    let p %MemPtr Token mem_ptr_wrap 16
    let q mem_ptr_add p 8
    if flag:
        then: store mem_ptr_addr p Token 1
        else: store mem_ptr_addr p Token 2
    consume load mem_ptr_addr q
    0

fn main %impure fn void i32 \void:
    probe true
"#;
    let path = stdlib_root().join("partial_move_raw.nepl");
    check_error_at(path.clone(), source, Cell::Uninit, "load");
    let partial = source.replace(
        "store mem_ptr_addr p Token 1",
        "store mem_ptr_addr q Token 1",
    );
    check_error_at(path.clone(), &partial, Cell::Uninit, "load");
    let other_arm = source.replace(
        "store mem_ptr_addr p Token 2",
        "store mem_ptr_addr q Token 2",
    );
    check_error_at(path.clone(), &other_arm, Cell::Uninit, "load");
    let initialized = partial.replace(
        "store mem_ptr_addr p Token 2",
        "store mem_ptr_addr q Token 2",
    );
    harness::compile_src_with_options_at_path(
        path,
        &initialized,
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            verbose: false,
            profile: None,
            test_mode: false,
        },
    );
}

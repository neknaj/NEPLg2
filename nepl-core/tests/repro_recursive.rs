use nepl_core::diagnostic::Diagnostic;
use nepl_core::loader::Loader;
use nepl_core::{compile_module_with_source_map, CompileOptions, CompileTarget};
use std::path::PathBuf;

mod harness;

fn compile_recursive_test(source: &str) -> Result<Vec<u8>, Vec<Diagnostic>> {
    let mut loader = Loader::new(stdlib_root());
    let loaded = loader
        .load_inline("<test>".into(), source.to_string())
        .expect("load");

    match compile_module_with_source_map(
        loaded.module,
        Some(&loaded.source_map),
        CompileOptions {
            target: Some(CompileTarget::Wasi),
            verbose: false,
            profile: None,
            test_mode: false,
        },
    ) {
        Ok(artifact) => Ok(artifact.wasm),
        Err(nepl_core::error::CoreError::Diagnostics(ds)) => {
            for d in &ds {
                eprintln!("DIAG: {}", d.message);
            }
            Err(ds)
        }
        Err(e) => {
            eprintln!("OTHER ERR: {:?}", e);
            Err(Vec::new())
        }
    }
}

fn stdlib_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("stdlib")
}

const TREE: &str = r#"#entry main
#target std
#import "core/field" as field
#import "core/result" as *
#import "core/traits/drop" as *
#import "alloc/collections/vec" as *

struct A:
    b %Vec B
enum B:
    A %A
    Leaf %i32
"#;

const DROP_B: &str = r#"
impl Drop for B:
    fn drop %impure fn &B unit \_value:
        unit
"#;

fn recursive_program(elements: &str, drop_impl: &str) -> String {
    format!(
        r#"{TREE}
{drop_impl}
fn main %impure fn void i32 \void:
    let v %Vec B:
        unwrap_ok new
        {elements}
    let a A v
    let b B::A a
    match b:
        B::A a1:
            let v1 %Vec B field::get a1 "b"
            let n len &v1
            free v1
            n
        B::Leaf _:
            9
"#
    )
}

#[test]
fn recursive_struct_enum_instantiation() {
    for (items, expected) in [("", 0), ("|> push B::Leaf 11 |> unwrap_ok", 1)] {
        let source = recursive_program(items, DROP_B);
        assert_eq!(harness::run_main_wasi_i32(&source), expected, "{source}");
    }
}

#[test]
fn recursive_payload_without_copy_or_drop_fails_at_collection_operations() {
    let source = recursive_program("", "");
    let errors = compile_recursive_test(&source).expect_err("B has no element cleanup contract");
    let codes: Vec<_> = errors
        .iter()
        .filter(|d| d.severity == nepl_core::diagnostic::Severity::Error)
        .map(|d| d.code.as_str())
        .collect();
    assert_eq!(codes, ["type.trait_bound.unsatisfied"; 2], "{errors:?}");
}

#[test]
fn recursive_reference_through_generic_calls_keeps_the_parent_borrow_live() {
    let source = r#"#entry main
#target std
#no_prelude
#import "core/option" as *
#import "core/field" as field
#import "core/math/i32" as *

struct Chain:
    value %i32
    parent %Option &Chain

fn identity <.T> %fn .T .T \x: x

fn main %fn void i32 \void:
    let parent Chain 37 Option::None
    let link %Option &Chain some identity &parent
    let moved parent
    match link:
        Option::None: 0
        Option::Some prior: add moved.value *field::get_ref prior "value"
"#;
    let errors = compile_recursive_test(source)
        .expect_err("the shared reference stored in the result must retain its origin");
    assert!(
        errors.iter().any(|d| d.code.as_str() == "resource.borrow.move_from_shared"),
        "{errors:#?}",
    );
    assert!(!errors.iter().any(|d| d.code.as_str() == "resource.cell.uninit"));
}

#[test]
fn recursive_reference_through_generic_calls_preserves_the_parent() {
    for expression in [
        "some &parent",
        "identity Option::Some &parent",
        "some identity &parent",
    ] {
        let source = format!(
            r#"#entry main
#target core
#no_prelude
#import "core/option" as *
#import "core/field" as field
#import "core/math/i32" as *

struct Chain:
    value %i32
    parent %Option &Chain

fn identity <.T> %fn .T .T \x: x

fn main %fn void i32 \void:
    let parent Chain 37 Option::None
    let link %Option &Chain {expression}
    let current Chain 5 link
    match current.parent:
        Option::None: 0
        Option::Some prior: add current.value *field::get_ref prior "value"
"#
        );
        assert_eq!(harness::run_main_i32(&source), 42, "{source}");
    }
}

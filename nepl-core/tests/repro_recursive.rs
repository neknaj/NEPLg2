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
        ()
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
    for (items, expected) in [("", 0), ("|> push (B::Leaf 11) |> unwrap_ok", 1)] {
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

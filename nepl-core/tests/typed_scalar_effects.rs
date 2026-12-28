//! MemPtr による幅の選択、低水準定義の検証、Resource IR での判定を照合する。

use nepl_core::effects::RawMemoryOp;
use nepl_core::loader::{LoadResult, Loader, LoaderError};
use nepl_core::{
    compile_module_with_source_map, BuildProfile, CompileOptions, CompileTarget, CoreError,
};
use std::path::PathBuf;
use wasmi::{Engine, Linker, Module, Store};

const STDLIB_SCALARS: &str = include_str!("../../stdlib/core/mem/pointer/scalar.nepl");

/// 低水準関数への参照だけを差し替えて、宣言、本体、選択した定義の違いを個別に検査する。
const SCALARS: &str = r#"#no_prelude
#import "core/mem/types" as *
#import "core/mem/internal" as *
#import "core/mem/raw" as raw
#import "core/option" as *
#import "core/result" as *
pub fn load %fn MemPtr u8 Option i32 \p:
    Option::Some raw::load_u8 mem_ptr_addr p
pub fn store %fn MemPtr u8 fn i32 Result unit str \p\v:
    raw::store_u8 mem_ptr_addr p v
    Result::Ok unit
pub fn load %fn MemPtr i32 Option i32 \p:
    Option::Some raw::load_i32 mem_ptr_addr p
pub fn store %fn MemPtr i32 fn i32 Result unit str \p\v:
    raw::store_i32 mem_ptr_addr p v
    Result::Ok unit
"#;

const BOTH: &str = r#"#entry main
#target core
#no_prelude
#import "core/mem" as mem
#import "core/mem" as { MemPtr, load, store }
#import "core/result" as *
#import "core/option" as *
#import "core/math/i32" as *
fn main %impure fn void i32 \void:
    let bytes unwrap_ok mem::alloc_region_bytes<u8> 4
    let words unwrap_ok mem::alloc_region_bytes<i32> 4
    unwrap_ok mem::store mem::region_ptr &bytes 257
    unwrap_ok store mem::region_ptr &words 257
    let b unwrap load mem::region_ptr &bytes
    let w unwrap mem::load mem::region_ptr &words
    unwrap_ok mem::dealloc_region bytes
    unwrap_ok mem::dealloc_region words
    add b w
"#;

fn loaded(program: &str, trusted: bool, scalars: &str) -> LoadResult {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../stdlib");
    let entry = if trusted {
        root.join("compiler/typed_scalar_test.nepl")
    } else {
        PathBuf::from("typed_scalar_test.nepl")
    };
    Loader::new(root)
        .load_inline_with_provider(entry, program.into(), &mut |path| {
            if path.ends_with("core/mem/pointer/scalar.nepl") {
                Ok(scalars.into())
            } else {
                std::fs::read_to_string(path)
                    .map_err(|error| LoaderError::Io(format!("{path:?} {error}")))
            }
        })
        .expect("load scalar fixture")
}

fn compile(program: &str, trusted: bool) -> Result<Vec<u8>, CoreError> {
    compile_with_scalars(program, trusted, SCALARS)
}

fn compile_with_scalars(program: &str, trusted: bool, scalars: &str) -> Result<Vec<u8>, CoreError> {
    let input = loaded(program, trusted, scalars);
    compile_module_with_source_map(
        input.module,
        Some(&input.source_map),
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            profile: Some(BuildProfile::Debug),
            verbose: false,
            test_mode: false,
        },
    )
    .map(|artifact| artifact.wasm)
}

fn run(bytes: &[u8]) -> i32 {
    let engine = Engine::default();
    let mut store = Store::new(&engine, ());
    let module = Module::new(&engine, bytes).unwrap();
    let instance = Linker::new(&engine)
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    instance
        .get_typed_func::<(), i32>(&store, "main")
        .unwrap()
        .call(&mut store, ())
        .unwrap()
}

fn definitions(scalars: &str, target: CompileTarget) -> Vec<Option<RawMemoryOp>> {
    let input = loaded("#entry main\n#target core\n#no_prelude\n#import \"core/mem\" as mem\nfn main %fn void i32 \\void: 0\n", false, scalars);
    let typed = nepl_core::typecheck::typecheck(
        &input.module,
        target,
        BuildProfile::Debug,
        Some(&input.source_map),
    );
    let module = typed
        .module
        .unwrap_or_else(|| panic!("{:#?}", typed.diagnostics));
    let mut defs: Vec<_> = module
        .functions
        .iter()
        .filter(|f| {
            let path = input.source_map.path(f.span.file_id).unwrap();
            path.to_string_lossy()
                .replace('\\', "/")
                .ends_with("/core/mem/pointer/scalar.nepl")
                && matches!(f.origin_name.as_str(), "load" | "store")
        })
        .collect();
    defs.sort_by_key(|f| f.span.start);
    assert_eq!(defs.len(), 4);
    defs.iter().map(|f| f.raw_memory_op).collect()
}

fn rejects(source: &str, trusted: bool, expected: &[(&str, &str, &str)]) {
    rejects_with_scalars(source, trusted, SCALARS, expected);
}

fn rejects_with_scalars(
    source: &str,
    trusted: bool,
    scalars: &str,
    expected: &[(&str, &str, &str)],
) {
    let Err(CoreError::Diagnostics(errors)) = compile_with_scalars(source, trusted, scalars) else {
        panic!("expected {expected:?} for {source}");
    };
    for &(code, marker, detail) in expected {
        let start = source.find(marker).unwrap();
        assert!(
            errors.iter().any(|e| e.code.as_str() == code
                && e.primary.span.start as usize == start
                && e.message.contains(detail)),
            "expected {code} at {marker}, with {detail}; got {errors:#?}"
        );
    }
}

#[test]
fn overloads_choose_the_width_of_the_pointer() {
    use RawMemoryOp::*;
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        assert_eq!(
            definitions(SCALARS, target),
            [Some(LoadU8), Some(StoreU8), Some(Load), Some(Store)]
        );
    }
    for (program, trusted) in [
        (BOTH.to_owned(), false),
        (BOTH.replace("%impure fn", "%fn"), true),
    ] {
        for scalars in [SCALARS, STDLIB_SCALARS] {
            assert_eq!(
                run(&compile_with_scalars(&program, trusted, scalars).unwrap()),
                258
            );
        }
    }
}

#[test]
fn a_mismatched_width_or_ambiguous_body_does_not_prove_a_scalar_operation() {
    let swapped = SCALARS
        .replace("_u8", "_temp")
        .replace("_i32", "_u8")
        .replace("_temp", "_i32");
    assert_eq!(definitions(&swapped, CompileTarget::Wasm), [None; 4]);
    let mixed = SCALARS
        .replace(
            "    Option::Some raw::load_u8",
            "    let _ raw::load_i32 mem_ptr_addr p\n    Option::Some raw::load_u8",
        )
        .replace(
            "    raw::store_i32",
            "    raw::store_u8 mem_ptr_addr p v\n    raw::store_i32",
        );
    use RawMemoryOp::*;
    assert_eq!(
        definitions(&mixed, CompileTarget::Wasm),
        [None, Some(StoreU8), Some(Load), None]
    );
}

#[test]
fn callers_outside_the_stdlib_keep_the_selected_memory_effect() {
    let pure = BOTH.replace("%impure fn", "%fn");
    let code = "effect.pure.calls_impure";
    rejects(
        &pure,
        false,
        &[
            (code, "mem::store mem", "'store_u8'"),
            (code, "store mem::region_ptr &words", "'store'"),
            (code, "load mem::region_ptr &bytes", "'load_u8'"),
            (code, "mem::load mem", "'load'"),
        ],
    );
}

#[test]
fn a_store_only_initializes_its_own_cell() {
    let byte = BOTH.replace(
        "let b unwrap load mem::region_ptr &bytes",
        "let next %MemPtr u8 unwrap_ok mem::region_ptr_at &bytes 1\n    let b unwrap load next",
    );
    let word = BOTH
        .replace("alloc_region_bytes<i32> 4", "alloc_region_bytes<i32> 8")
        .replace(
            "let w unwrap mem::load mem::region_ptr &words",
            "let next %MemPtr i32 unwrap_ok mem::region_ptr_at &words 4\n    let w unwrap mem::load next",
        );
    // Option を直接構築する定義と、アドレスを検査して分岐する定義で同じ条件を課す。
    for scalars in [SCALARS, STDLIB_SCALARS] {
        for (source, marker) in [(&byte, "load next"), (&word, "mem::load next")] {
            rejects_with_scalars(
                source,
                false,
                scalars,
                &[("resource.cell.uninit", marker, "")],
            );
        }
    }
}

#[test]
fn a_read_before_binding_or_branching_requires_the_cell_at_the_call_site() {
    let missing = BOTH.replace("    unwrap_ok mem::store mem::region_ptr &bytes 257\n", "");
    let raw = "raw::load_u8 mem_ptr_addr p";
    for body in [
        format!("let result Option::Some {raw}\n    result"),
        format!("let value {raw}\n    if lt value 0:\n        then: Option::None\n        else: Option::Some value"),
        format!("let value {raw}\n    match Option::Some value:\n        Option::Some x: Option::Some x\n        Option::None: Option::None"),
    ] {
        let scalars = SCALARS
            .replace("#no_prelude", "#no_prelude\n#import \"core/math/i32\" as *")
            .replace(&format!("Option::Some {raw}"), &body);
        rejects_with_scalars(
            &missing,
            false,
            &scalars,
            &[("resource.cell.uninit", "load mem::region_ptr &bytes", "")],
        );
        assert_eq!(run(&compile_with_scalars(BOTH, false, &scalars).unwrap()), 258);
    }
}

#[test]
fn direct_call_evidence_is_not_a_function_value_permission() {
    let indirect = BOTH
        .replace(
            "    unwrap_ok mem::store mem",
            "    let put %fn MemPtr u8 fn i32 Result unit str @mem::store\n    unwrap_ok put mem",
        )
        .replace(
            "    unwrap_ok store mem",
            "    let put_word %fn MemPtr i32 fn i32 Result unit str @store\n    unwrap_ok put_word mem",
        )
        .replace(
            "    let b unwrap load mem",
            "    let read_byte %fn MemPtr u8 Option i32 @load\n    let b unwrap read_byte mem",
        )
        .replace(
            "    let w unwrap mem::load mem",
            "    let read %fn MemPtr i32 Option i32 @mem::load\n    let w unwrap read mem",
        );
    for trusted in [false, true] {
        rejects(
            &indirect,
            trusted,
            &[
                (
                    "resource.raw.memory_outside_boundary",
                    "mem::store\n",
                    "store_u8",
                ),
                (
                    "resource.raw.memory_outside_boundary",
                    "store\n    unwrap_ok put_word",
                    "store",
                ),
                (
                    "resource.raw.memory_outside_boundary",
                    "load\n    let b unwrap read_byte",
                    "load_u8",
                ),
                (
                    "resource.raw.memory_outside_boundary",
                    "mem::load\n",
                    "load",
                ),
            ],
        );
    }
}

#[test]
fn neither_an_unrelated_signature_nor_an_external_callee_is_the_checked_definition() {
    let wrong = SCALARS
        .replace("MemPtr u8 Option i32", "MemPtr u8 i32")
        .replace("Option::Some raw::load_u8", "raw::load_u8")
        .replace(
            "MemPtr i32 fn i32 Result unit str",
            "MemPtr i32 fn i32 unit",
        )
        .replace(
            "    raw::store_i32 mem_ptr_addr p v\n    Result::Ok unit",
            "    raw::store_i32 mem_ptr_addr p v",
        );
    use RawMemoryOp::*;
    assert_eq!(
        definitions(&wrong, CompileTarget::Wasm),
        [None, Some(StoreU8), Some(Load), None]
    );
    let external = SCALARS
        .replace(
            "pub fn load %fn MemPtr u8",
            "#extern \"env\" \"read\" fn load_u8 %fn i32 i32\npub fn load %fn MemPtr u8",
        )
        .replace("raw::load_u8", "load_u8");
    assert_eq!(
        definitions(&external, CompileTarget::Wasm),
        [None, Some(StoreU8), Some(Load), Some(Store)]
    );
}

#[test]
fn a_raw_external_named_load_or_store_gets_no_direct_call_proof() {
    let source = r#"#entry main
#target core
#no_prelude
#extern "env" "load_i32" fn load %fn i32 i32
#extern "env" "store_i32" fn store %fn i32 fn i32 unit
fn main %fn void i32 \void:
    store 16 7
    load 16
"#;
    rejects(
        source,
        true,
        &[
            ("effect.pure.calls_impure", "store 16", "'store'"),
            ("effect.pure.calls_impure", "load 16", "'load'"),
        ],
    );
}

#[test]
fn a_borrowed_pointer_with_unproven_origin_still_requires_a_boundary() {
    let source = BOTH
        .replace(
            "fn main ",
            "fn read %impure fn MemPtr u8 Option i32 \\p: load p\nfn main ",
        )
        .replace("let b unwrap load ", "let b unwrap read ");
    rejects(
        &source,
        false,
        &[("resource.raw.memory_outside_boundary", "load p\n", "MemPtr")],
    );
    assert_eq!(run(&compile(&source, true).unwrap()), 258);
}

#[test]
fn scalar_and_generic_raw_operations_share_a_name_but_keep_their_signatures() {
    let source = BOTH
        .replace("#import \"core/mem\" as mem", "#import \"core/mem\" as mem\n#import \"core/mem/raw\" as *\n#import \"core/mem/internal\" as *")
        .replace("    let w unwrap mem::load mem::region_ptr &words", "    let ptr mem_ptr_addr mem::region_ptr &words\n    let val %i32 load ptr\n    store ptr add val 1\n    let w unwrap mem::load mem::region_ptr &words");
    assert_eq!(run(&compile(&source, true).unwrap()), 259);
}

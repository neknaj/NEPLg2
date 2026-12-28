//! 型付き fill の使用位置と選択された定義を、実際の標準ライブラリで照合する。

use std::path::PathBuf;

use nepl_core::loader::Loader;
use nepl_core::{
    compile_module_with_source_map, BuildProfile, CompileOptions, CompileTarget, CoreError,
};

fn compile(source: &str, in_stdlib: bool) -> Result<(), CoreError> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../stdlib");
    let path = if in_stdlib {
        root.join("compiler/typed_fill_test.nepl")
    } else {
        PathBuf::from("typed_fill_test.nepl")
    };
    let loaded = Loader::new(root)
        .load_inline(path, source.to_string())
        .expect("load source");
    compile_module_with_source_map(
        loaded.module,
        Some(&loaded.source_map),
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            profile: Some(BuildProfile::Debug),
            verbose: false,
            test_mode: false,
        },
    )
    .map(|_| ())
}

fn assert_rejected(source: &str, in_stdlib: bool, code: &str, marker: &str) {
    let Err(CoreError::Diagnostics(errors)) = compile(source, in_stdlib) else {
        panic!("expected {code} at {marker}");
    };
    assert!(
        errors.iter().any(|error| error.code.as_str() == code
            && error.primary.span.start as usize == source.find(marker).unwrap()),
        "expected {code} at {marker}, got {errors:#?}"
    );
}

const BOTH_WIDTHS: &str = r#"#entry main
#target core
#no_prelude
#import "core/mem" as mem
#import "core/mem" as { fill }
#import "core/result" as *
fn main %fn void i32 \void:
    let bytes unwrap_ok mem::alloc_region_bytes<u8> 4
    let words unwrap_ok mem::alloc_region_bytes<i32> 4
    unwrap_ok mem::fill mem::region_ptr &bytes 4 71
    unwrap_ok fill mem::region_ptr &words 1 300
    unwrap_ok mem::dealloc_region bytes
    unwrap_ok mem::dealloc_region words
    0
"#;

#[test]
fn stdlib_resolves_qualified_and_imported_fill_by_element_width() {
    compile(BOTH_WIDTHS, true).expect("typed byte and word fills");
}

#[test]
fn ordinary_pure_code_keeps_memory_effect_checks_for_both_widths() {
    let Err(CoreError::Diagnostics(errors)) = compile(BOTH_WIDTHS, false) else {
        panic!("ordinary code must not acquire a stdlib operation boundary");
    };
    for (marker, operation) in [
        ("mem::fill mem", "fill_bytes"),
        ("fill mem::region_ptr &words", "fill"),
    ] {
        assert!(
            errors.iter().any(|error| {
                error.code.as_str() == "effect.pure.calls_impure"
                    && error.message.contains(&format!("'{operation}'"))
                    && error.primary.span.start as usize == BOTH_WIDTHS.find(marker).unwrap()
            }),
            "{errors:#?}"
        );
    }
}

#[test]
fn stdlib_fills_a_borrowed_region_before_returning_the_owned_buffer() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as mem
#import "alloc/io/bytebuf" as *
#import "core/result" as *
fn table %fn i32 ByteBuf \count:
    let region unwrap_ok io_bytebuf_alloc_region count
    let ptr io_bytebuf_region_ptr &region
    unwrap_ok mem::fill ptr count 255
    io_bytebuf_finish_region region count
fn main %impure fn void i32 \void:
    let bytes table 12
    free bytes
    0
"#;
    compile(source, true).expect("fill the private buffer before transferring ownership");
}

fn checked_fill_operations(
    bytes: &str,
    words: &str,
) -> Vec<Option<nepl_core::effects::RawMemoryOp>> {
    let source = format!(
        r#"#entry main
#target core
#no_prelude
#import "core/mem/types" as *
#import "core/mem/internal" as *
#import "core/mem/raw" as *
#import "core/result" as *
fn fill %fn MemPtr u8 fn i32 fn i32 Result unit str \ptr\count\value:
    {bytes}
    Result::Ok unit
fn fill %fn MemPtr i32 fn i32 fn i32 Result unit str \ptr\count\value:
    {words}
    Result::Ok unit
fn main %fn void i32 \void: 0
"#
    );
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../stdlib");
    let loaded = Loader::new(root.clone())
        .load_inline(root.join("compiler/typed_width.nepl"), source)
        .expect("load typed definitions");
    let checked = nepl_core::typecheck::typecheck(
        &loaded.module,
        CompileTarget::Wasm,
        BuildProfile::Debug,
        Some(&loaded.source_map),
    );
    assert!(
        checked.diagnostics.iter().all(|diagnostic| !matches!(
            diagnostic.severity,
            nepl_core::diagnostic::Severity::Error
        )),
        "{:#?}",
        checked.diagnostics
    );
    let module = checked
        .module
        .unwrap_or_else(|| panic!("{:#?}", checked.diagnostics));
    let mut definitions: Vec<_> = module
        .functions
        .iter()
        .filter(|f| f.origin_name == "fill")
        .collect();
    assert_eq!(definitions.len(), 2);
    definitions.sort_by_key(|def| def.span.start);
    definitions.iter().map(|def| def.raw_memory_op).collect()
}

#[test]
fn pointer_width_must_agree_with_the_body_of_the_selected_definition() {
    use nepl_core::effects::RawMemoryOp::{Fill, FillBytes};
    let bytes = "memset_u8 mem_ptr_addr ptr count value";
    let words = "fill_i32 mem_ptr_addr ptr count value";
    assert_eq!(
        checked_fill_operations(bytes, words),
        [Some(FillBytes), Some(Fill)]
    );
    assert_eq!(checked_fill_operations(words, bytes), [None, None]);
}

#[test]
fn one_store_has_the_right_width_but_does_not_fill_the_range() {
    let bytes = "store_u8 mem_ptr_addr ptr value";
    let words = "store_i32 mem_ptr_addr ptr value";
    assert_eq!(checked_fill_operations(bytes, words), [None, None]);
}

#[test]
fn a_typed_signature_alone_or_an_ambiguous_body_cannot_prove_fill() {
    let mixed = "memset_u8 mem_ptr_addr ptr count value\n    fill_i32 mem_ptr_addr ptr count value";
    assert_eq!(checked_fill_operations("", mixed), [None, None]);
}

#[test]
fn a_raw_external_named_fill_has_no_typed_definition() {
    let source = r#"#entry main
#target core
#no_prelude
#extern "env" "fill_u8" fn fill %fn i32 fn i32 fn i32 unit
fn main %fn void i32 \void:
    fill 16 4 7
    0
"#;
    assert_rejected(source, true, "effect.pure.calls_impure", "fill 16");
}

#[test]
fn obtaining_a_function_value_does_not_prove_a_direct_fill() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as mem
#import "core/mem" as { MemPtr }
#import "core/result" as *
fn main %impure fn void i32 \void:
    let f %fn MemPtr u8 fn i32 fn i32 Result unit str @mem::fill
    let region unwrap_ok mem::alloc_region_bytes<u8> 4
    unwrap_ok f mem::region_ptr &region 4 1
    unwrap_ok mem::dealloc_region region
    0
"#;
    assert_rejected(
        source,
        true,
        "resource.raw.memory_outside_boundary",
        "mem::fill",
    );
}

use super::*;
use nepl_core::diagnostic::Diagnostic;

fn program(body: &str) -> String {
    format!(
        r#"#entry main
#indent 4
#target core
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *
{body}"#
    )
}

fn boundary_errors(source: &str) -> Vec<Diagnostic> {
    let Err(nepl_core::CoreError::Diagnostics(diagnostics)) =
        compile_resource_source_with_target(source, CompileTarget::Wasm)
    else {
        panic!("expected a checked pointer diagnostic");
    };
    let mut errors = diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect::<Vec<_>>();
    assert!(!errors.is_empty());
    assert!(
        errors
            .iter()
            .all(|diagnostic| diagnostic.code.as_str() == "resource.raw.memory_outside_boundary"),
        "{errors:#?}"
    );
    errors.sort_by_key(|diagnostic| diagnostic.primary.span.start);
    errors
}

fn sites<'a>(source: &'a str, errors: &[Diagnostic]) -> Vec<&'a str> {
    errors
        .iter()
        .map(|error| {
            let span = error.primary.span;
            &source[span.start as usize..span.end as usize]
        })
        .collect()
}

#[test]
fn nested_result_payload_keeps_allocation_identity_across_calls_and_locals() {
    let source = program(
        r#"
fn forward %fn Result Result RegionToken u8 str str RegionToken u8 \input:
    let r unwrap_ok input
    unwrap_ok r

fn main %impure fn void i32 \void:
    let nested %Result Result RegionToken u8 str str Result::Ok alloc_region<u8> 8
    let region forward nested
    let p unwrap_ok region_ptr_at<u8,u8> &region 0
    unwrap_ok store_u8 p 65
    let first unwrap load_u8 p
    unwrap_ok dealloc_region region
    first
"#,
    );

    compile_resource_source_with_target(&source, CompileTarget::Wasm)
        .expect("both Result payloads must originate in the allocated region");
}

#[test]
fn enum_and_branch_results_keep_identity_through_an_indirect_call() {
    let source = program(
        r#"
enum Entry:
    Held %Result RegionToken u8 str

fn forward %fn bool fn Result RegionToken u8 str RegionToken u8 \flag\input:
    let wrapped Entry::Held input
    let selected if flag wrapped wrapped
    let r match selected:
        Entry::Held x:
            x
    let extract %fn Result RegionToken u8 str RegionToken u8 @unwrap_ok
    extract r

fn main %impure fn void i32 \void:
    let region forward true alloc_region<u8> 8
    let p region_ptr &region
    unwrap_ok store_u8 p 65
    let first unwrap load_u8 p
    unwrap_ok dealloc_region region
    first
"#,
    );

    compile_resource_source_with_target(&source, CompileTarget::Wasm)
        .expect("the function value must extract the original region");
}

#[test]
fn borrowed_payload_transfers_its_region_pointer() {
    let source = program(
        r#"
fn forward %fn &Result RegionToken u8 str MemPtr u8 \input:
    match input:
        Result::Ok r:
            region_ptr r
        Result::Err _:
            #intrinsic "unreachable" <> ()

fn main %impure fn void i32 \void:
    let input alloc_region<u8> 8
    let p forward &input
    let region unwrap_ok input
    unwrap_ok store_u8 p 65
    let first unwrap load_u8 p
    unwrap_ok dealloc_region region
    first
"#,
    );

    compile_resource_source_with_target(&source, CompileTarget::Wasm)
        .expect("a borrowed payload must keep the identity of the region");
}

#[test]
fn allocation_count_and_offset_parameters_are_not_pointer_inputs() {
    let source = program(
        r#"
fn run %impure fn i32 impure fn i32 i32 \n\offset:
    let region unwrap_ok alloc_region<u8> n
    let p unwrap_ok region_ptr_at<u8,u8> &region offset
    unwrap_ok store_u8 p 65
    let first unwrap load_u8 p
    unwrap_ok dealloc_region region
    first

fn main %impure fn void i32 \void:
    run 8 1
"#,
    );

    compile_resource_source_with_target(&source, CompileTarget::Wasm)
        .expect("the size and offset are independent of the address origin");
}

#[test]
fn a_valid_branch_cannot_prove_its_other_branch_or_invalidate_the_original() {
    let source = program(
        r#"
fn pick %fn MemPtr u8 fn MemPtr u8 fn bool MemPtr u8 \good\other\guard:
    if:
        guard
        then other
        else good

fn run %impure fn MemPtr u8 impure fn bool i32 \unknown\choose:
    let region unwrap_ok alloc_region<u8> 8
    let valid region_ptr &region
    let mut p if choose unknown valid
    unwrap_ok store_u8 p 65
    let forwarded pick valid unknown choose
    unwrap load_u8 forwarded
    set p valid
    unwrap_ok store_u8 p 65
    let first unwrap load_u8 pick valid valid choose
    unwrap_ok dealloc_region region
    first

fn main %impure fn void i32 \void:
    let region unwrap_ok alloc_region<u8> 8
    let result run region_ptr &region true
    unwrap_ok dealloc_region region
    result
"#,
    );

    let errors = boundary_errors(&source);
    assert_eq!(sites(&source, &errors), ["store_u8", "load_u8"]);
    assert_eq!(
        errors[0].primary.span.start as usize,
        source.find("store_u8 p").unwrap()
    );
    assert_eq!(
        errors[1].primary.span.start as usize,
        source.find("load_u8 forwarded").unwrap()
    );
}

#[test]
fn checked_bulk_access_reports_only_the_unproven_pointer() {
    let source = program(
        r#"
#import "core/mem/internal" as *

fn pick %fn MemPtr u8 fn MemPtr u8 MemPtr u8 \good\other:
    other

fn main %impure fn void i32 \void:
    let region unwrap_ok alloc_region<u8> 8
    let p pick region_ptr &region mem_ptr_wrap<u8> 16
    let valid region_ptr &region
    unwrap_ok mem_copy valid p 1
    unwrap_ok mem_move p valid 1
    unwrap_ok dealloc_region region
    0
"#,
    );

    let errors = boundary_errors(&source);
    assert_eq!(
        sites(&source, &errors),
        ["mem_ptr_wrap", "mem_copy", "mem_move"]
    );
    assert!(errors[0].message.contains("cannot create a `MemPtr`"));
    assert!(errors[1].message.contains("argument 2"));
    assert!(errors[2].message.contains("argument 1"));
    for error in errors {
        assert!(error.helps.iter().any(|help| help.contains("region_ptr")));
        assert!(!error.message.contains("__void"));
        assert!(!error.message.contains("Place {"));
    }
}

#[test]
fn zero_length_typed_transfers_do_not_access_empty_pointers() {
    let source = program(
        r#"
#import "alloc/io/bytebuf" as *

fn main %impure fn void i32 \void:
    let bytes io_bytebuf_empty
    let empty io_bytebuf_data_ptr_ref &bytes
    unwrap_ok mem_move empty empty 0
    let result mem_copy empty empty 0
    io_bytebuf_free bytes
    match result:
        Result::Ok _: 1
        Result::Err _: 0
"#,
    );

    compile_resource_source_with_target(&source, CompileTarget::Wasm)
        .expect("the checked implementations return before accessing either pointer");
}

#[test]
fn other_counts_still_require_both_pointer_origins() {
    let source = program(
        r#"
#import "alloc/io/bytebuf" as *

fn main %impure fn void i32 \void:
    let bytes io_bytebuf_empty
    let empty io_bytebuf_data_ptr_ref &bytes
    let n 0
    unwrap_ok mem_copy empty empty 1
    unwrap_ok mem_move empty empty -1
    let result mem_copy empty empty n
    io_bytebuf_free bytes
    match result:
        Result::Ok _: 1
        Result::Err _: 0
"#,
    );

    let errors = boundary_errors(&source);
    assert_eq!(
        sites(&source, &errors),
        ["mem_copy", "mem_copy", "mem_move", "mem_move", "mem_copy", "mem_copy"]
    );
}

#[test]
fn raw_memory_calls_have_no_zero_length_exception() {
    let source = r#"
#entry main
#indent 4
#target core
#import "core/mem/raw" as raw

fn main %impure fn void i32 \void:
    raw::mem_copy 0 0 0
    raw::mem_move 0 0 0
    0
"#;

    let errors = boundary_errors(source);
    assert_eq!(sites(source, &errors), ["raw::mem_copy", "raw::mem_move"]);
    for (error, name) in errors.iter().zip(["mem_copy", "mem_move"]) {
        assert!(error.message.contains("raw addresses"));
        assert!(!error.message.contains("__void"));
        assert!(error.helps.iter().any(|help| {
            help.contains(name) && help.contains("core/mem") && help.contains("MemPtr")
        }));
    }
}

#[test]
fn a_user_defined_mem_copy_still_checks_its_body() {
    let source = r#"
#entry main
#indent 4
#target core

#import "core/mem" as memory
#import "core/mem/types" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *
#import "alloc/io/bytebuf" as *

fn mem_copy %impure fn MemPtr u8 impure fn MemPtr u8 impure fn i32 Result unit str \dst\src\count:
    memory::store_u8 dst count

fn main %impure fn void i32 \void:
    let bytes io_bytebuf_empty
    let empty io_bytebuf_data_ptr_ref &bytes
    let result mem_copy empty empty 0
    io_bytebuf_free bytes
    match result:
        Result::Ok _: 1
        Result::Err _: 0
"#;

    let errors = boundary_errors(source);
    assert_eq!(sites(source, &errors), ["memory::store_u8"]);
}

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
    unwrap_ok store p 65
    let first unwrap load p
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
    unwrap_ok store p 65
    let first unwrap load p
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
            #intrinsic "unreachable"

fn main %impure fn void i32 \void:
    let input alloc_region<u8> 8
    let p forward &input
    let region unwrap_ok input
    unwrap_ok store p 65
    let first unwrap load p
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
    unwrap_ok store p 65
    let first unwrap load p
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
    unwrap_ok store p 65
    let forwarded pick valid unknown choose
    unwrap_ok store forwarded 65
    unwrap load forwarded
    set p valid
    unwrap_ok store p 65
    let first unwrap load pick valid valid choose
    unwrap_ok dealloc_region region
    first

fn main %impure fn void i32 \void:
    let region unwrap_ok alloc_region<u8> 8
    let result run region_ptr &region true
    unwrap_ok dealloc_region region
    result
"#,
    );

    // 初期化の検査は effect 検査に先行する。選択結果に直接書き込み、
    // 引数の確保元だけが未証明の状態で各操作の位置を検査する。
    let errors = boundary_errors(&source);
    assert_eq!(sites(&source, &errors), ["store", "store", "load"]);
    assert_eq!(
        errors[0].primary.span.start as usize,
        source.find("store p").unwrap()
    );
    assert_eq!(
        errors[1].primary.span.start as usize,
        source.find("store forwarded").unwrap()
    );
    assert_eq!(
        errors[2].primary.span.start as usize,
        source.find("load forwarded").unwrap()
    );
}

#[test]
fn borrowed_region_origin_reaches_a_callee_through_multiple_callers() {
    let source = program(
        r#"
fn prepare %impure fn &RegionToken u8 unit \region:
    let p %MemPtr u8 unwrap_ok region_ptr_at region 3
    unwrap_ok fill p 2 65

fn forward %impure fn &RegionToken u8 unit \input:
    prepare input

fn main %impure fn void i32 \void:
    let first %RegionToken u8 unwrap_ok alloc_region 8
    let second %RegionToken u8 unwrap_ok alloc_region 6
    prepare &first
    forward &second
    unwrap_ok dealloc_region second
    unwrap_ok dealloc_region first
    0
"#,
    );

    compile_resource_source_with_target(&source, CompileTarget::Wasm)
        .expect("every caller supplies a borrow of allocated storage");
}

#[test]
fn a_borrowed_region_cannot_prove_a_neighboring_pointer_parameter() {
    let source = program(
        r#"
fn prepare %impure fn &RegionToken u8 impure fn MemPtr u8 impure fn bool unit \region\other\flag:
    let p %MemPtr u8 unwrap_ok region_ptr_at region 3
    let selected if flag other p
    unwrap_ok fill selected 1 65
    unwrap_ok fill p 1 66
    unwrap_ok fill other 1 67

fn main %impure fn void i32 \void:
    let first %RegionToken u8 unwrap_ok alloc_region 8
    let second %RegionToken u8 unwrap_ok alloc_region 6
    prepare &first region_ptr &second false
    unwrap_ok dealloc_region second
    unwrap_ok dealloc_region first
    0
"#,
    );

    let errors = boundary_errors(&source);
    assert_eq!(sites(&source, &errors), ["fill", "fill"]);
    for (error, site) in errors.iter().zip(["fill selected", "fill other"]) {
        assert_eq!(error.primary.span.start as usize, source.find(site).unwrap());
    }
}

#[test]
fn indirect_call_prevents_a_single_direct_call_from_proving_every_input() {
    let source = program(
        r#"
fn prepare %impure fn &RegionToken u8 unit \region:
    let p %MemPtr u8 unwrap_ok region_ptr_at region 3
    unwrap_ok fill p 2 65

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    prepare &region
    let indirect %impure fn &RegionToken u8 unit @prepare
    indirect &region
    unwrap_ok dealloc_region region
    0
"#,
    );

    let errors = boundary_errors(&source);
    assert_eq!(sites(&source, &errors), ["fill"]);
}

#[test]
fn recursive_region_arguments_require_an_allocation_and_all_incoming_paths() {
    let source = program(
        r#"
fn token_factory %impure fn void RegionToken u8 \void:
    unwrap_ok alloc_region 8

fn ping %impure fn &RegionToken u8 impure fn bool i32 \region\again:
    let p %MemPtr u8 region_ptr region
    unwrap_ok store p 65
    if:
        again
        then pong region false
        else 0

fn pong %impure fn &RegionToken u8 impure fn bool i32 \region\again:
    let q %MemPtr u8 region_ptr region
    unwrap_ok fill q 1 66
    if:
        again
        then ping region false
        else 0

fn run_pair %impure fn void i32 \void:
    let a %RegionToken u8 unwrap_ok alloc_region 8
    let b token_factory
    let _ ping &a true
    let result pong &b true
    unwrap_ok dealloc_region a
    unwrap_ok dealloc_region b
    result

fn main %impure fn void i32 \void:
    run_pair
"#,
    );
    let (module, types) = monomorphize_resource_source(&source);
    // 本体がない接続先を含む場合と、閉路外からの呼び出しがない場合を区別する。
    for omitted in [None, Some("token_factory"), Some("run_pair")] {
        let mut ir = lower_hir_module(&module, &types);
        if let Some(name) = omitted {
            let count = ir.functions.len();
            ir.functions.retain(|f| f.origin_name != name);
            assert_eq!(ir.functions.len() + 1, count);
        }
        for _ in 0..2 {
            let report = check_resource_effect_boundaries_typed(&ir, &types);
            assert!(!report.functions.is_empty());
            let mut seen = 0;
            for function in &ir.functions {
                let site = match function.origin_name.as_str() {
                    "ping" => "store p",
                    "pong" => "fill q",
                    _ => continue,
                };
                seen += 1;
                let sites = report.diagnostics.iter().filter_map(|error| match error {
                    ResourceEffectBoundaryDiagnostic::CheckedMemPtrOutsideBoundary {
                        function: name, span, ..
                    } if name == &function.name => Some(span.start as usize),
                    _ => None,
                }).collect::<Vec<_>>();
                let expected = omitted.map(|_| source.find(site).unwrap());
                assert_eq!(sites.as_slice(), expected.as_slice(), "{omitted:?} {site}");
            }
            assert_eq!(seen, 2);
            ir.functions.reverse();
        }
    }
}

#[test]
fn a_foreign_region_cannot_inherit_an_allocation_from_another_call_or_branch() {
    let source = program(
        r#"
fn foreign %impure fn void SOURCE_TYPE \void:
    LOCAL

fn prepare %impure fn &RegionToken u8 unit \region:
    let p %MemPtr u8 unwrap_ok region_ptr_at region 3
    unwrap_ok fill p 2 65

fn choose %impure fn bool SOURCE_TYPE \flag:
    if flag foreign LOCAL

fn run %impure fn bool i32 \flag:
    let first %RegionToken u8 unwrap_ok alloc_region 8
    prepare &first
    let second %RegionToken u8 EXTRACT
    prepare &second
    unwrap_ok dealloc_region second
    unwrap_ok dealloc_region first
    0

fn main %impure fn void i32 \void:
    run true
"#,
    );
    // 外部由来のトークンに関する所有権の診断とは独立に、effect の判定を検査する。
    for (ty, allocation, extract) in [
        ("RegionToken u8", "unwrap_ok alloc_region 8", "VALUE"),
        ("Result RegionToken u8 str", "alloc_region 8", "unwrap_ok VALUE"),
    ] {
        for value in ["foreign", "if flag foreign LOCAL", "choose flag"] {
            let input = source
                .replace("SOURCE_TYPE", ty)
                .replace("EXTRACT", extract)
                .replace("VALUE", value)
                .replace("LOCAL", allocation);
            let (module, types) = monomorphize_resource_source(&input);
            let mut ir = lower_hir_module(&module, &types);
            // 型と呼び出しを残し、外部接続と同じく本体と由来の要約を持たない状態にする。
            let count = ir.functions.len();
            ir.functions.retain(|f| f.origin_name != "foreign");
            assert_eq!(ir.functions.len() + 1, count);
            let prepare = ir.functions.iter().find(|f| f.origin_name == "prepare").unwrap();
            let report = check_resource_effect_boundaries_typed(&ir, &types);
            let sites = report
                .diagnostics
                .iter()
                .filter_map(|error| match error {
                    ResourceEffectBoundaryDiagnostic::CheckedMemPtrOutsideBoundary {
                        function, argument_index, span, ..
                    } if function == &prepare.name => Some((*argument_index, span.start as usize)),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(sites, [(0, input.find("fill p").unwrap())], "{ty} {value}");
        }
    }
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
    let bytes empty
    let empty data_ptr &bytes
    unwrap_ok mem_move empty empty 0
    let result mem_copy empty empty 0
    free bytes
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
    let bytes empty
    let empty data_ptr &bytes
    let n 0
    unwrap_ok mem_copy empty empty 1
    unwrap_ok mem_move empty empty -1
    let result mem_copy empty empty n
    free bytes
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
    memory::store dst count

fn main %impure fn void i32 \void:
    let bytes empty
    let empty data_ptr &bytes
    let result mem_copy empty empty 0
    free bytes
    match result:
        Result::Ok _: 1
        Result::Err _: 0
"#;

    let errors = boundary_errors(source);
    assert_eq!(sites(source, &errors), ["memory::store"]);
}

#[test]
fn checked_pointer_host_output_keeps_its_base_and_offset_through_calls() {
    let source = r#"#entry main
#target wasi
#no_prelude
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/result" as *

#extern "wasi_snapshot_preview1" "args_sizes_get" fn sizes %impure fn i32 impure fn i32 i32

fn host %impure fn MemPtr u8 impure fn MemPtr u8 i32 \first\second:
    sizes mem_ptr_addr first mem_ptr_addr second

fn pass %impure fn MemPtr u8 impure fn MemPtr u8 i32 \a\b:
    host a b

fn main %impure fn void i32 \void:
    let scratch %RegionToken u8 unwrap_ok alloc_region 12
    let iov region_ptr &scratch
    let nread mem_ptr_add iov 8
    let result pass iov nread
    unwrap_ok dealloc_region scratch
    result
"#;
    for (address, required) in [
        ("mem_ptr_add iov 8", 12_u64),
        ("mem_ptr_add mem_ptr_add iov 4 4", 12_u64),
        ("mem_ptr_add iov 9", 13_u64),
    ] {
        let source = source.replace("mem_ptr_add iov 8", address);
        let (module, mut types) = typecheck_resource_source_with_target(&source, CompileTarget::Wasi);
        let mono = nepl_core::monomorphize::monomorphize(&mut types, module);
        assert!(mono.unresolved_trait_calls.is_empty(), "{:?}", mono.unresolved_trait_calls);
        let resource = lower_hir_module(&mono.module, &types);
        let report = check_resource_owner_obligations(&resource, &types);
        if required == 12 {
            assert!(report.diagnostics.is_empty(), "{address}: {:#?}", report.diagnostics);
        } else {
            assert!(
                matches!(report.diagnostics.as_slice(), [
                    ResourceOwnerDiagnostic::OwnerUnavailable {
                        function,
                        operation: ResourceOwnerOperation::ExternalIoPayloadExtent,
                        state: OwnerState::Live { .. },
                        extent_mismatch: Some(bytes),
                        ..
                    }
                ] if function.starts_with("main__")
                    && bytes.required_bytes == required && bytes.available_bytes == 12),
                "{address}: {:#?}", report.diagnostics
            );
        }
    }
}

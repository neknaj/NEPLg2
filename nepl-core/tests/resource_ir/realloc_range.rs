//! 再確保前の初期化範囲と、成功後に書き込んだ範囲の境界を検査する。
use super::{
    check_resource_initialized_moves, lower_hir_module, typecheck_resource_source_with_target,
    CompileTarget, ResourceCheckDiagnostic, ResourceCheckOperation,
};

const GROW: &str = r#"#entry main
#target wasi
#indent 4
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/math" as *

fn id %fn i32 i32 \x: x

fn main %impure fn void i32 \void:
    let mut cap %i32 4
    let mut buf %i32 alloc_raw cap
    memset_u8 buf cap 0
    let mut done %bool false
    while not done:
        do:
            let next_cap %i32 mul cap 2
            let grown %i32 realloc_raw buf cap next_cap
            if eq grown 0:
                then: unit
                else:
                    set buf grown
                    memset_u8 add buf cap sub next_cap cap 0
                    set cap next_cap
            set done true
    let i %i32 id 5
    let value %i32 if and ge i 0 lt i cap:
        then: load_u8 add buf i
        else: 0
    dealloc_raw buf cap
    value
"#;

fn check(source: &str, readable: bool) {
    let (module, types) = typecheck_resource_source_with_target(source, CompileTarget::Wasi);
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    let errors: Vec<_> = report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match diagnostic {
            ResourceCheckDiagnostic::CellUnavailable {
                function,
                operation,
                span,
                ..
            } if function.starts_with("main__") => Some((operation, span.start as usize)),
            _ => None,
        })
        .collect();
    if readable {
        assert!(errors.is_empty(), "{source}\n{errors:?}");
    } else {
        assert_eq!(
            errors,
            [(
                &ResourceCheckOperation::RawMemoryLoadCell,
                source.find("load_u8").unwrap()
            )],
            "{source}\n{errors:?}"
        );
    }
}

#[test]
fn successful_reallocation_and_exact_tail_initialize_the_new_range() {
    check(GROW, true);
    check(&GROW.replace("lt i cap", "le i cap"), false);
}

#[test]
fn a_tail_requires_the_original_initialized_bytes_and_a_successful_reallocation() {
    for (original, changed) in [
        ("memset_u8 buf cap 0", "memset_u8 buf sub cap 1 0"),
        ("if eq grown 0", "if ne grown 0"),
        ("add buf cap", "add buf add cap 1"),
        ("mul cap 2", "-2"),
        ("sub next_cap cap", "sub sub next_cap cap 1"),
        ("sub next_cap cap", "-1"),
        ("sub next_cap cap", "sub cap next_cap"),
        (
            "set buf grown",
            "set buf grown\n                    set cap 1",
        ),
    ] {
        check(&GROW.replace(original, changed), false);
    }
}

#[test]
fn an_initial_offset_or_length_is_not_a_proof_for_later_iterations() {
    let twice = GROW
        .replace("set done true", "set done or eq grown 0 ge cap 16")
        .replace("id 5", "id 15");
    check(&twice, true);
    check(&twice.replace("add buf cap", "add buf 4"), false);
    check(&twice.replace("sub next_cap cap", "4"), false);
    check(&twice.replace("sub next_cap cap", "sub next_cap 4"), false);
}

#[test]
fn a_matching_tail_on_a_different_allocation_does_not_extend_the_result() {
    let source = GROW
        .replace(
            "let mut done",
            "let spare %i32 alloc_raw 8\n    let mut done",
        )
        .replace("add buf cap", "add spare cap")
        .replace(
            "dealloc_raw buf cap",
            "dealloc_raw spare 8\n    dealloc_raw buf cap",
        );
    check(&source, false);
}

#[test]
fn shrinking_never_copies_bytes_past_the_new_end() {
    let source = GROW
        .replace("mul cap 2", "2")
        .replace("lt i cap", "lt i 4")
        .replace("id 5", "id 2");
    check(&source, false);
}

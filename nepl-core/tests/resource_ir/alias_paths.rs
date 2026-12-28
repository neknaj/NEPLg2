use super::*;

fn check_alias_paths(body: &str) -> Vec<CellState> {
    let source = format!(
        r#"
#entry main
#indent 4
#target core
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/raw" as *

struct Token:
    f %fn i32 i32

fn token_id %fn i32 i32 \x:
    x

enum Side:
    Left
    Right

fn pass_through %fn MemPtr Token MemPtr Token \value:
    value

fn choose_ptr %fn bool fn MemPtr Token fn MemPtr Token MemPtr Token \flag\p\other:
{body}

fn run %impure fn bool i32 \flag:
    let p %MemPtr Token mem_ptr_wrap<Token> 16
    let other mem_ptr_add<Token> p 8
    let q choose_ptr flag p other
    store<Token> mem_ptr_addr p Token @token_id
    store<Token> mem_ptr_addr other Token @token_id
    let a load<Token> mem_ptr_addr p
    let b load<Token> mem_ptr_addr q
    0

fn main %impure fn void i32 \void:
    run false
"#
    );
    let (module, types) = monomorphize_resource_source(&source);
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    report
        .diagnostics
        .into_iter()
        .map(|diagnostic| match diagnostic {
            ResourceCheckDiagnostic::CellUnavailable {
                operation: ResourceCheckOperation::RawMemoryLoadCell,
                state,
                span,
                ..
            } => {
                assert_eq!(
                    span.start as usize,
                    source.find("load<Token> mem_ptr_addr q").unwrap(),
                    "{body}"
                );
                state
            }
            other => panic!("unexpected diagnostic for {body}: {other:?}"),
        })
        .collect()
}

#[test]
fn an_alias_keeps_the_same_address_through_branches_and_matches() {
    for (value, expected) in [("p", vec![CellState::Moved]), ("other", vec![])] {
        for body in [
            format!("    {value}"),
            format!("    if flag:\n        then:\n            {value}\n        else:\n            {value}"),
            format!(
                "    let side if flag Side::Left Side::Right\n    match side:\n        Side::Left:\n            {value}\n        Side::Right:\n            {value}"
            ),
        ] {
            assert_eq!(check_alias_paths(&body), expected, "{body}");
        }
    }
}

#[test]
fn forwarding_the_same_pointer_keeps_its_address_and_its_raw_field_together() {
    for (value, expected) in [("p", vec![CellState::Moved]), ("other", vec![])] {
        for body in [
            format!("    if flag:\n        then pass_through {value}\n        else {value}"),
            format!("    if flag:\n        then pass_through {value}\n        else pass_through {value}"),
            format!(
                "    let side if flag Side::Left Side::Right\n    match side:\n        Side::Left:\n            pass_through {value}\n        Side::Right:\n            {value}"
            ),
        ] {
            assert_eq!(check_alias_paths(&body), expected, "{body}");
        }
    }
}

#[test]
fn unused_pointer_is_not_a_return_candidate_after_a_nested_selection() {
    let source = r#"#entry main
#target core
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

enum Side:
    Left
    Right

fn choose %fn bool fn MemPtr u8 fn MemPtr u8 fn MemPtr u8 MemPtr u8 \flag\first\unused\third:
    let side if flag Side::Left Side::Right
    match side:
        Side::Left: if flag first third
        Side::Right: third

fn run %impure fn bool i32 \flag:
    let region %RegionToken u8 unwrap_ok alloc_region 3
    let first region_ptr &region
    let second %MemPtr u8 unwrap_ok region_ptr_at &region 1
    let third %MemPtr u8 unwrap_ok region_ptr_at &region 2
    unwrap_ok store first 17
    unwrap_ok store third 99
    let result unwrap load choose flag first second third
    unwrap_ok dealloc_region region
    result

fn main %impure fn void i32 \void:
    run true
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the second byte is never selected");
    for changed in [
        source.replace("first third", "unused third"),
        source.replace("Side::Right: third", "Side::Right: unused"),
        source.replace("unwrap_ok store first 17", ""),
        source.replace("unwrap_ok store third 99", ""),
    ] {
        assert_compile_resource_source_reports_code(
            &changed,
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
}

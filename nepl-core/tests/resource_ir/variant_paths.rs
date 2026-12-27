use super::*;
use nepl_core::resource::ResourceOwnerCheckReport;

/// 呼び出し元では、成功した経路だけで値を読む。
fn checked_load(body: &str) -> Vec<ResourceCheckDiagnostic> {
    check_caller(
        body,
        r#"            let result %i32 match write_if flag p:
                Result::Err _:
                    0
                Result::Ok _:
                    match load_i32 p:
                        Option::None:
                            0
                        Option::Some x:
                            x"#,
    )
}

fn check_caller(body: &str, caller: &str) -> Vec<ResourceCheckDiagnostic> {
    let source = format!(
        r#"
#entry main
#indent 4
#target std

#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *
#import "core/option" as *
#import "core/result" as *

fn write_if %fn bool fn MemPtr i32 Result unit str \flag\p:
    let raw mem_ptr_addr p
{body}

fn main %fn bool i32 \flag:
    let allocated %Result RegionToken i32 str alloc_region 1
    match allocated:
        Result::Err _:
            0
        Result::Ok region:
            let p region_ptr &region
{caller}
            match dealloc_region region:
                Result::Err _:
                    0
                Result::Ok _:
                    result
"#
    );
    let (module, types) = typecheck_resource_source(&source);
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    report.diagnostics
}

fn assert_uninitialized(body: &str) {
    assert_read_failure(checked_load(body));
}

fn assert_read_failure(diagnostics: Vec<ResourceCheckDiagnostic>) {
    assert!(
        diagnostics.iter().any(|d| matches!(
            d,
            ResourceCheckDiagnostic::CellUnavailable {
                function,
                operation: ResourceCheckOperation::RawMemoryLoadCell,
                state: CellState::Uninit | CellState::MaybeMoved,
                ..
            } if function == "main" || function.starts_with("main__")
        )),
        "{diagnostics:#?}"
    );
}

#[test]
fn same_variant_must_initialize_on_every_return_path() {
    assert_uninitialized(
        r#"    if:
        flag
        then:
            store_i32 raw 123
            Result::Ok unit
        else:
            Result::Ok unit"#,
    );
}

#[test]
fn same_variant_preserves_common_writes() {
    let diagnostics = checked_load(
        r#"    if:
        flag
        then:
            store_i32 raw 123
            Result::Ok unit
        else:
            store_i32 raw 456
            Result::Ok unit"#,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn matching_return_variant_preserves_store_on_the_success_path() {
    let diagnostics = checked_load(
        r#"    let option %Option i32 if flag Option::None Option::Some 12
    match option:
        Option::Some v:
            store_i32 raw v
            Result::Ok unit
        Option::None:
            Result::Err "skip""#,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn match_arms_returning_the_same_variant_require_a_common_write() {
    assert_uninitialized(
        r#"    let option %Option i32 if flag Option::Some 12 Option::None
    match option:
        Option::Some v:
            store_i32 raw v
            Result::Ok unit
        Option::None:
            Result::Ok unit"#,
    );
}

#[test]
fn unknown_return_variant_cannot_certify_other_successes() {
    assert_uninitialized(
        r#"    let other %Result unit str Result::Ok unit
    if:
        flag
        then:
            store_i32 raw 123
            Result::Ok unit
        else:
            other"#,
    );
}

#[test]
fn an_empty_first_path_cannot_gain_a_write_from_a_later_one() {
    assert_uninitialized(
        r#"    if:
        flag
        then:
            Result::Ok unit
        else:
            store_i32 raw 123
            Result::Ok unit"#,
    );
}

#[test]
fn an_unreachable_success_does_not_weaken_a_guaranteed_store() {
    let diagnostics = checked_load(
        r#"    if:
        true
        then:
            store_i32 raw 123
            Result::Ok unit
        else:
            Result::Ok unit"#,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn a_range_written_on_only_one_success_path_is_not_guaranteed() {
    assert_uninitialized(
        r#"    if:
        flag
        then:
            fill_i32 raw 1 10
            Result::Ok unit
        else:
            Result::Ok unit"#,
    );
}

#[test]
fn a_common_initialized_range_is_available_on_success() {
    let diagnostics = checked_load(
        r#"    if:
        flag
        then:
            fill_i32 raw 1 10
            Result::Ok unit
        else:
            fill_i32 raw 1 20
            Result::Ok unit"#,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn a_returned_range_cannot_satisfy_a_read_before_the_write() {
    assert_uninitialized(READ_BEFORE_WRITE);
}

#[test]
fn an_unconditional_write_cannot_initialize_a_prior_load() {
    assert_uninitialized(
        r#"    if:
        flag
        then:
            let _ load_i32 raw
            fill_i32 raw 1 10
            Result::Ok unit
        else:
            fill_i32 raw 1 20
            Result::Ok unit"#,
    );
}

#[test]
fn store_before_read_satisfies_the_requirement() {
    let diagnostics = checked_load(
        r#"    if:
        flag
        then:
            fill_i32 raw 1 10
            let _ load_i32 raw
            Result::Ok unit
        else:
            Result::Err "skip""#,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

const READ_BEFORE_WRITE: &str = r#"    if:
        flag
        then:
            let _ load_i32 raw
            fill_i32 raw 1 10
            Result::Ok unit
        else:
            Result::Err "skip""#;

#[test]
fn ignoring_the_result_keeps_the_callees_read_requirement() {
    assert_read_failure(check_caller(
        READ_BEFORE_WRITE,
        r#"            let _ write_if flag p
            let result %i32 0"#,
    ));
}

#[test]
fn a_later_write_cannot_initialize_the_callees_read() {
    assert_read_failure(check_caller(
        READ_BEFORE_WRITE,
        r#"            let r write_if flag p
            store_i32 mem_ptr_addr p 0
            let result %i32 match r:
                Result::Ok _:
                    1
                Result::Err _:
                    0"#,
    ));
}

#[test]
fn initialization_at_call_time_satisfies_the_callees_read() {
    let diagnostics = check_caller(
        READ_BEFORE_WRITE,
        r#"            store_i32 mem_ptr_addr p 0
            let _ write_if flag p
            let result %i32 0"#,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

/// 呼び出し側と関数内で別々の分岐を選び、同一の所有値を二重の Result に格納する。
fn nested_return_owners(on_ok: &str, on_err: &str) -> ResourceOwnerCheckReport {
    let source = format!(
        r#"#target wasm
#entry main
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as {{ Vec }}
#import "core/result" as *

fn wrap <.T, .E> %fn Result .T .E fn bool Result Result .T .E Result .T .E \value\success:
    if success (Result::Ok value) (Result::Err value)

fn release %impure fn Result Vec i32 Vec i32 unit \result:
    match result:
        Result::Ok payload:
            v::free payload
        Result::Err payload:
            v::free payload

fn main %impure fn bool impure fn bool i32 \inner\outer:
    let payload %Vec i32 unwrap_ok v::new
    let carried %Result Vec i32 Vec i32 if inner (Result::Ok payload) (Result::Err payload)
    match wrap carried outer:
        Result::Ok value:
            {on_ok}
        Result::Err value:
            {on_err}
    0
"#
    );
    let (module, types) = monomorphize_resource_source(&source);
    check_resource_owner_obligations(&lower_hir_module(&module, &types), &types)
}

#[test]
fn nested_return_moves_the_owner_through_each_pair_of_variants() {
    let report = nested_return_owners("release value", "release value");
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
}

#[test]
fn nested_return_requires_cleanup_for_both_outer_variants() {
    for (ok, err) in [
        ("release value", "let _ value"),
        ("let _ value", "release value"),
    ] {
        let report = nested_return_owners(ok, err);
        assert!(
            report.diagnostics.iter().any(|d| matches!(
                d,
                ResourceOwnerDiagnostic::OwnerLeaked { .. }
                    | ResourceOwnerDiagnostic::OwnerMaybeLeaked { .. }
            )),
            "{:#?}",
            report.diagnostics
        );
    }
}

/// 戻り値の候補である整数と、実際の割り当てに由来する所有者を分けて検査する。
fn alternative_owners(
    first: &str,
    second: &str,
    on_some: &str,
    on_none: &str,
) -> ResourceOwnerCheckReport {
    let source = format!(
        r#"#target core
#entry main
#no_prelude
#import "core/math" as *
#import "core/option" as *
#import "core/mem/allocator" as *

fn select %fn i32 fn i32 Option i32 \x\y:
    if gt x y some x some y

fn main %fn void i32 \void:
    let a %i32 {first}
    let b %i32 {second}
    match select a b:
        Option::Some value:
            {on_some}
        Option::None:
            {on_none}
    0
"#
    );
    let (module, types) = monomorphize_resource_source(&source);
    check_resource_owner_obligations(&lower_hir_module(&module, &types), &types)
}

#[test]
fn integer_candidates_in_a_shared_payload_do_not_create_owners() {
    let report = alternative_owners("1", "3", "let _ value", "unit");
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
    let report = alternative_owners("alloc_raw 8", "a", "dealloc_raw value 8", "dealloc_raw a 8");
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
}

#[test]
fn selecting_between_addresses_does_not_release_either_of_them() {
    let both = "dealloc_raw a 8\n            dealloc_raw b 8";
    for (a, b, on_none) in [
        ("alloc_raw 8", "alloc_raw 8", both),
        ("alloc_raw 8", "99", "dealloc_raw a 8"),
        ("99", "alloc_raw 8", "dealloc_raw b 8"),
    ] {
        let report = alternative_owners(a, b, "dealloc_raw value 8", on_none);
        assert!(
            report.diagnostics.iter().any(|d| matches!(
                d,
                ResourceOwnerDiagnostic::OwnerLeaked { .. }
                    | ResourceOwnerDiagnostic::OwnerMaybeLeaked { .. }
            )),
            "{a} {b}: {:#?}",
            report.diagnostics
        );
    }
    let report = alternative_owners("alloc_raw 8", "alloc_raw 8", both, both);
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
}

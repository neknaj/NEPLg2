//! 書き込みを途中で中止できる場合、全範囲を読めるのは完了した枝だけである。
use super::{
    check_resource_initialized_moves, lower_hir_module, monomorphize_resource_source,
    ResourceCheckDiagnostic, ResourceCheckOperation,
};

const FORWARD: &str = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/math/bool" as *
#import "core/result" as *
#import "core/option" as *

fn emit %fn i32 fn MemPtr u8 Result unit str \limit\base:
    let mut cursor 0
    let mut active true
    while and active lt cursor limit:
        do:
            match store mem_ptr_add base cursor 65:
                Result::Ok _: set cursor add cursor 1
                Result::Err _: set active false
    if eq cursor limit:
        then: Result::Ok unit
        else: Result::Err "incomplete"

fn main %impure fn void i32 \void:
    let data %RegionToken u8 unwrap_ok alloc_region 8
    unwrap_ok emit 4 region_ptr &data
    let byte unwrap load %MemPtr u8 unwrap_ok region_ptr_at &data 3
    unwrap_ok dealloc_region data
    byte
"#;

fn backward() -> String {
    FORWARD
        .replace("cursor 0", "cursor limit")
        .replace("lt cursor limit", "gt cursor 0")
        .replace(
            "match store mem_ptr_add base cursor",
            "let next sub cursor 1\n            match store mem_ptr_add base next",
        )
        .replace("set cursor add cursor 1", "set cursor next")
        .replace("eq cursor limit", "eq cursor 0")
}

fn check(source: &str, readable: bool) {
    let (module, types) = monomorphize_resource_source(source);
    let resource = lower_hir_module(&module, &types);
    let diagnostics = check_resource_initialized_moves(&resource, &types).diagnostics;
    if readable {
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    } else {
        assert!(
            diagnostics.iter().any(|d| matches!(d,
                ResourceCheckDiagnostic::CellUnavailable {
                    operation: ResourceCheckOperation::RawMemoryLoadCell, function, ..
                } if function.starts_with("main__")
            )),
            "expected an uninitialized byte in {source}\n{diagnostics:#?}"
        );
    }
}

#[test]
fn both_directions_require_the_checked_end_point() {
    let backward = backward();
    for source in [FORWARD, backward.as_str()] {
        check(source, true);
        check(&source.replace("&data 3", "&data 4"), false);
        check(
            &source.replace("Result::Err \"incomplete\"", "Result::Ok unit"),
            false,
        );
        check(&source.replace("unwrap_ok emit", "let _ emit"), false);
        check(
            &source.replace("if eq cursor", "if or active eq cursor"),
            false,
        );
        check(
            &source.replace("while and active", "while or active"),
            false,
        );
        let advanced_on_failure = source
            .replace("Result::Ok _: set cursor", "Result::Err _: set cursor")
            .replace("Result::Err _: set active", "Result::Ok _: set active");
        assert_ne!(advanced_on_failure, source);
        check(&advanced_on_failure, false);
    }
    let reordered = FORWARD
        .replace("lt cursor limit", "gt limit cursor")
        .replace("add cursor 1", "add 1 cursor")
        .replace("eq cursor limit", "and active eq limit cursor");
    check(&reordered, true);
    let inverted = backward.replace(
        "if eq cursor 0:\n        then: Result::Ok unit\n        else: Result::Err \"incomplete\"",
        "if ne cursor 0:\n        then: Result::Err \"incomplete\"\n        else: Result::Ok unit",
    );
    assert_ne!(inverted, backward);
    check(&inverted, true);
}

#[test]
fn advancing_requires_the_matching_completed_byte_store() {
    for (source, changes) in [
        (
            FORWARD.to_string(),
            vec![
                ("cursor 0", "cursor 1"),
                ("base cursor", "base add cursor 1"),
                ("add cursor 1", "add cursor 2"),
                ("add cursor 1", "sub cursor 1"),
                ("set active false", "set cursor add cursor 1"),
                (
                    "if eq cursor limit:",
                    "set cursor limit\n    if eq cursor limit:",
                ),
            ],
        ),
        (
            backward(),
            vec![
                ("let mut cursor limit", "let mut cursor sub limit 1"),
                ("base next", "base cursor"),
                ("sub cursor 1", "sub cursor 2"),
                ("set cursor next", "set cursor add cursor 1"),
                ("set active false", "set cursor next"),
                ("if eq cursor 0:", "set cursor 0\n    if eq cursor 0:"),
            ],
        ),
    ] {
        for (pattern, replacement) in changes {
            let invalid = source.replace(pattern, replacement);
            assert_ne!(invalid, source);
            check(&invalid, false);
        }
    }
}

#[test]
fn the_written_interval_belongs_to_the_actual_destination() {
    let source = FORWARD
        .replace("emit", "encode")
        .replace("cursor", "offset")
        .replace("limit", "size")
        .replace(
            r"fn MemPtr u8 Result unit str \size\base:",
            r"fn MemPtr u8 fn MemPtr u8 Result unit str \size\other\base:",
        )
        .replace(
            "match store mem_ptr_add base offset 65:",
            "let address mem_ptr_add base offset\n            match store address 65:",
        )
        .replace(
            "unwrap_ok encode 4 region_ptr &data",
            "let neighbor %RegionToken u8 unwrap_ok alloc_region 8\n    \
             unwrap_ok encode 4 region_ptr &neighbor region_ptr &data",
        )
        .replace(
            "unwrap_ok dealloc_region data",
            "unwrap_ok dealloc_region neighbor\n    unwrap_ok dealloc_region data",
        );
    check(&source, true);
    check(
        &source.replace("mem_ptr_add base", "mem_ptr_add other"),
        false,
    );
    check(
        &source.replace("region_ptr_at &data", "region_ptr_at &neighbor"),
        false,
    );
    let selected = source.replace(
        "let address mem_ptr_add base offset",
        "let chosen if eq offset 0 base other\n            let address mem_ptr_add chosen offset",
    );
    check(&selected, false);
    let reassigned = source
        .replace("let mut offset", "let mut destination base\n    let mut offset")
        .replace("let address mem_ptr_add base", "let address mem_ptr_add destination")
        .replace(
            "Result::Ok _: set offset add offset 1",
            "Result::Ok _:\n                    set offset add offset 1\n                    set destination other",
        );
    check(&reassigned, false);
}

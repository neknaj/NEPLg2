use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::path::PathBuf;

use crate::diagnostic::Severity;
use crate::loader::Loader;
use crate::resource::lower_hir_module;
use crate::{BuildProfile, CompileTarget};

use super::super::initialized_alias_flow::compute_raw_cell_address_return_summaries;
use super::{
    compute_i32_scalar_return_summaries, I32ScalarReturnFacts, PlaceProjection,
    RawCellAddressReturnSummaryIndex, ResourceSummaryDependencyGraph,
};

fn summaries(source: &str) -> BTreeMap<String, I32ScalarReturnFacts> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("stdlib");
    let loaded = Loader::new(root.clone())
        .load_inline(root.join("aggregate_scalar_origins.nepl"), source.to_string())
        .unwrap();
    let checked = crate::typecheck::typecheck(
        &loaded.module,
        CompileTarget::Wasm,
        BuildProfile::Release,
        Some(&loaded.source_map),
    );
    assert!(
        checked.diagnostics.iter().all(|d| d.severity != Severity::Error),
        "{:#?}",
        checked.diagnostics
    );
    let mut types = checked.types;
    let mono = crate::monomorphize::monomorphize(&mut types, checked.module.unwrap());
    let module = lower_hir_module(&mono.module, &types);
    let raw = compute_raw_cell_address_return_summaries(&module, &types);
    let (scalars, _) = compute_i32_scalar_return_summaries(
        &module,
        &types,
        &RawCellAddressReturnSummaryIndex::new(&raw),
        &ResourceSummaryDependencyGraph::build(&module),
        None,
        None,
    )
    .unwrap();
    module.functions.iter().map(|function| {
        let facts = scalars.iter()
            .find(|summary| summary.function == function.name)
            .map(|summary| summary.facts.clone())
            .unwrap_or_default();
        (function.origin_name.clone(), facts)
    }).collect()
}

fn size_sources(facts: &I32ScalarReturnFacts, tag: &str) -> Vec<usize> {
    let field = [
        PlaceProjection::EnumPayload { variant: tag.into() },
        PlaceProjection::Field { index: 1, offset_bytes: 4 },
    ];
    facts.aliases.iter()
        .filter(|alias| alias.return_projection == field && alias.parameter_projection.is_empty())
        .map(|alias| alias.parameter_index)
        .collect()
}

#[test]
fn input_origins_are_independent_of_primitive_copy_implementations() {
    for import in ["", r#"#import "core/traits/copy/primitive" as *"#] {
        let source = alloc::format!(
            r#"
#entry main
#target core
#no_prelude
{import}

fn forward %fn i32 i32 \input:
    input

fn replace %fn i32 fn i32 i32 \old\new:
    let mut current old
    set current new
    forward current

fn main %fn void i32 \void:
    replace 4 7
"#,
        );
        let all = summaries(&source);
        for (name, expected) in [("forward", 0), ("replace", 1)] {
            let facts = &all[name];
            let sources = facts.aliases.iter()
                .filter(|alias| alias.return_projection.is_empty() && alias.parameter_projection.is_empty())
                .map(|alias| alias.parameter_index)
                .collect::<Vec<_>>();
            assert_eq!(sources, [expected], "{import} {name}: {facts:#?}");
        }
    }
}

#[test]
fn nested_scalar_origins_survive_value_transfers_only_on_agreeing_paths() {
    let all = summaries(
        r#"
#entry main
#target core
#no_prelude

struct Pair:
    marker %i32
    size %i32

enum Status:
    Ready %Pair
    Refused %Pair

fn make_pair %fn i32 fn i32 Pair \mark\size:
    Pair mark size

fn reserve %fn i32 fn i32 fn bool Status \old\requested\flag:
    if:
        flag
        then:
            let grown make_pair 7 requested
            Status::Ready grown
        else:
            Status::Refused make_pair 8 old

fn relay %fn i32 fn i32 fn bool Status \old\requested\flag:
    let status reserve old requested flag
    status

fn via_match %fn i32 fn i32 fn bool Status \old\requested\flag:
    match relay old requested flag:
        Status::Ready pair:
            Status::Ready pair
        Status::Refused pair:
            Status::Refused pair

fn mixed %fn i32 fn i32 fn bool Status \old\requested\flag:
    if:
        flag
        Status::Ready make_pair 2 old
        Status::Ready make_pair 2 requested

fn delegated %fn i32 fn i32 fn bool fn bool Status \old\requested\direct\flag:
    if:
        direct
        Status::Ready make_pair 3 requested
        relay 5 old flag

fn agreeing %fn i32 fn i32 fn bool fn bool Status \old\requested\direct\flag:
    if:
        direct
        Status::Ready make_pair 3 requested
        relay old requested flag

fn replace %fn i32 fn i32 Status \old\requested:
    let mut pair make_pair 1 requested
    set pair make_pair 2 old
    Status::Ready pair

fn main %fn void i32 \void:
    let _ via_match 1 2 true
    let _ mixed 1 2 false
    let _ delegated 1 2 false true
    let _ agreeing 1 2 true false
    let _ replace 1 2
    0
"#,
    );
    let pair = &all["make_pair"];
    assert!(pair.aliases.iter().any(|alias| {
        alias.return_projection == [PlaceProjection::Field { index: 1, offset_bytes: 4 }]
            && alias.parameter_index == 1
            && alias.parameter_projection.is_empty()
    }), "{pair:#?}");
    for name in ["reserve", "relay", "via_match", "agreeing"] {
        let facts = &all[name];
        assert_eq!(size_sources(facts, "Ready"), [1], "{name}: {facts:#?}");
        assert_eq!(size_sources(facts, "Refused"), [0], "{name}: {facts:#?}");
    }
    for name in ["mixed", "delegated"] {
        let facts = &all[name];
        assert!(size_sources(facts, "Ready").is_empty(), "{name}: {facts:#?}");
    }
    let replaced = &all["replace"];
    assert_eq!(size_sources(replaced, "Ready"), [0], "{replaced:#?}");
}

#[test]
fn pointer_fields_are_equal_only_when_every_path_returns_the_same_pointer() {
    let all = summaries(
        r#"
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *

enum Route:
    First
    Second

fn choose_pointer %fn MemPtr u8 fn MemPtr u8 fn bool MemPtr u8 \left\right\flag:
    if flag left right

fn same_pointer %fn MemPtr u8 fn bool MemPtr u8 \item\flag:
    if flag item item

fn route_pointer %fn MemPtr u8 fn MemPtr u8 fn Route MemPtr u8 \left\right\route:
    match route:
        Route::First:
            left
        Route::Second:
            right

fn loop_pointer %fn MemPtr u8 fn MemPtr u8 fn bool MemPtr u8 \left\right\flag:
    let mut current left
    let mut once flag
    while:
        once
        do:
            set current right
            set once false
    current

fn main %fn void i32 \void:
    let first %RegionToken u8 unwrap_ok alloc_region_bytes 4
    let second %RegionToken u8 unwrap_ok alloc_region_bytes 8
    let left region_ptr &first
    let right region_ptr &second
    let _ choose_pointer left right true
    let _ same_pointer left false
    let _ route_pointer left right Route::First
    let _ loop_pointer left right false
    unwrap_ok dealloc_region first
    unwrap_ok dealloc_region second
    0
"#,
    );
    for name in ["choose_pointer", "route_pointer", "loop_pointer"] {
        let facts = &all[name];
        assert!(facts.aliases.is_empty(), "{name}: {facts:#?}");
    }
    let facts = &all["same_pointer"];
    let [alias] = facts.aliases.as_slice() else {
        panic!("{facts:#?}");
    };
    let raw = [PlaceProjection::Field { index: 0, offset_bytes: 0 }];
    assert_eq!(alias.return_projection, raw);
    assert_eq!(alias.parameter_index, 0);
    assert_eq!(alias.parameter_projection, raw);
}

#[test]
fn successful_reallocation_preserves_the_requested_size_through_wrappers() {
    let all = summaries(
        r#"
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "alloc/io/bytebuilder/storage" as builder

fn main %fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region_bytes 4
    match builder::byte_builder_realloc_region_or_keep region 8:
        Result::Ok grown:
            let size region_size &grown
            unwrap_ok dealloc_region grown
            size
        Result::Err failure:
            unwrap_ok dealloc_region region_realloc_error_region failure
            0
"#,
    );
    for name in [
        "realloc_region_bytes_keep_relocating",
        "realloc_region_bytes_keep",
        "byte_builder_realloc_region_or_keep",
    ] {
        let facts = &all[name];
        assert_eq!(size_sources(facts, "Ok"), [1], "{name}: {facts:#?}");
        assert!(
            facts.aliases.iter().all(|entry| entry.parameter_index != 1 ||
                matches!(entry.return_projection.first(),
                    Some(PlaceProjection::EnumPayload { variant }) if variant == "Ok")),
            "{name}: {facts:#?}"
        );
    }
}

//! 同型の整数フィールドのうち、実際に格納先として使われたものだけで所有権を追跡する。
use super::*;
use nepl_core::resource::ResourceOwnerCheckReport;

fn check_address(address: &str) -> ResourceOwnerCheckReport {
    let source = format!(
        r#"#entry main
#target core
#import "core/field" as field
#import "core/math" as *
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *

struct Header:
    pointer %i32
    count %i32

fn attach %impure fn Header impure fn bool Header \header\flag:
    let base field::get header "pointer"
    let count field::get header "count"
    let _ add count 8
    {address}
    let entries alloc_raw 8
    if eq entries 0:
        then:
            #intrinsic "unreachable"
        else:
            store_i32 destination entries
            header

fn main %impure fn void i32 \void:
    let result attach Header 16 16 true
    field::get result "count"
"#
    );
    let (module, types) = typecheck_resource_source(&source);
    let ir = lower_hir_module(&module, &types);
    let mut report = check_resource_owner_obligations(&ir, &types);
    report
        .diagnostics
        .retain(|d| owner_diagnostic_function(d).starts_with("attach__"));
    report.functions.retain(|f| f.name.starts_with("attach__"));
    assert_eq!(report.functions.len(), 1);
    report
}

#[test]
fn only_the_address_field_carries_the_stored_owner_through_the_return() {
    for address in [
        "let destination add base 8",
        "let destination if flag:\n        then: add base 8\n        else: add base 8",
    ] {
        let report = check_address(address);
        assert!(report.diagnostics.is_empty(), "{address}\n{report:#?}");
        let owners = &report.functions[0].final_owners;
        assert!(
            owners.iter().any(|entry| {
                matches!(entry.state, OwnerState::Moved)
                    && matches!(
                        entry.place.projections.as_slice(),
                        [
                            PlaceProjection::Field { index: 0, .. },
                            PlaceProjection::StorageOffset(ResourceOffset::Known(8)),
                            PlaceProjection::Deref
                        ]
                    )
            }),
            "{address}\n{owners:#?}"
        );
        assert!(
            !owners.iter().any(|entry| {
                !matches!(entry.state, OwnerState::NoFreeObligation)
                    && matches!(
                        entry.place.projections.first(),
                        Some(PlaceProjection::Field { index: 1, .. })
                    )
            }),
            "{address}\n{owners:#?}"
        );
    }
}

#[test]
fn replacing_the_address_or_losing_its_origin_cannot_hide_a_leak() {
    for address in [
        "let mut destination add base 8\n    set destination 256",
        "let destination if flag:\n        then: add base 8\n        else: 256",
        "let destination if flag:\n        then: 256\n        else: add base 8",
        "let mut destination add base 8\n    if flag:\n        then: set destination 256\n        else: unit",
    ] {
        let report = check_address(address);
        assert!(
            matches!(
                report.diagnostics.as_slice(),
                [ResourceOwnerDiagnostic::OwnerLeaked { place, .. }]
                    if place.projections.last() == Some(&PlaceProjection::Deref)
            ),
            "{address}\n{report:#?}"
        );
    }
}

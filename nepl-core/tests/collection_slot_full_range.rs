use nepl_core::diagnostic::Severity;
use nepl_core::hir::HirModule;
use nepl_core::loader::Loader;
use nepl_core::resource::{
    check_resource_initialized_moves, lower_hir_module, CollectionSlotLifecycleRefutation,
    CollectionSlotState, ResourceCheckDiagnostic, ResourceCheckOperation,
};
use nepl_core::types::TypeCtx;
use nepl_core::{BuildProfile, CompileTarget};
use std::path::PathBuf;

fn stdlib_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("stdlib")
}

fn typecheck_stdlib_source(source: &str, relative_path: &str) -> (HirModule, TypeCtx) {
    let mut loader = Loader::new(stdlib_root());
    let loaded = loader
        .load_inline(stdlib_root().join(relative_path), source.to_string())
        .expect("load stdlib source with canonical source capabilities");
    let checked = nepl_core::typecheck::typecheck(
        &loaded.module,
        CompileTarget::Wasm,
        BuildProfile::Debug,
        Some(&loaded.source_map),
    );
    assert!(
        checked
            .diagnostics
            .iter()
            .all(|diagnostic| !matches!(diagnostic.severity, Severity::Error)),
        "typecheck diagnostics: {:#?}",
        checked.diagnostics
    );
    (checked.module.expect("typechecked module"), checked.types)
}

#[test]
fn source_loop_drop_traversal_summary_cleans_caller_initialized_range() {
    let source = full_range_drop_traversal_source("0", "add i 1");
    let (module, types) = typecheck_stdlib_source(
        &source,
        "alloc/collections/vec/source_full_range_drop_traversal.nepl",
    );
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);

    assert!(
        report.diagnostics.is_empty(),
        "source-level loop cleanup must produce a full initialized-range traversal proof that caller storage release can consume: {:#?}\nresource:\n{}",
        report.diagnostics,
        resource.dump_text()
    );
    assert!(
        report
            .functions
            .iter()
            .find(|function| function.name.starts_with("caller__"))
            .is_some_and(|function| {
                function
                    .final_collection_slots
                    .iter()
                    .all(|entry| !matches!(entry.state, CollectionSlotState::Initialized(_)))
            }),
        "caller must not retain initialized collection slots after summary replay: {:#?}",
        report.functions
    );
}

#[test]
fn public_owner_collection_api_uses_private_lifecycle_helpers() {
    let (module, types) = typecheck_stdlib_source(
        public_owner_collection_api_source(),
        "alloc/collections/vec/public_owner_collection_api.nepl",
    );
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);

    assert!(
        report.diagnostics.is_empty(),
        "public owner aggregate API must be able to use private collection lifecycle helpers and still prove cleanup generically: {:#?}\nresource:\n{}",
        report.diagnostics,
        resource.dump_text()
    );
    assert!(
        report
            .functions
            .iter()
            .find(|function| function.name.starts_with("public_collection_cleanup__"))
            .is_some_and(|function| {
                function
                    .final_collection_slots
                    .iter()
                    .all(|entry| !matches!(entry.state, CollectionSlotState::Initialized(_)))
            }),
        "public collection API must not retain initialized collection slots after private helper cleanup: {:#?}",
        report.functions
    );
}

#[test]
fn public_owner_collection_error_recovery_preserves_live_slot_state() {
    let (module, types) = typecheck_stdlib_source(
        public_owner_collection_error_recovery_source(),
        "alloc/collections/vec/public_owner_collection_error_recovery.nepl",
    );
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);

    assert!(
        report.diagnostics.is_empty(),
        "public owner aggregate Result::Err recovery must preserve live slot state until caller cleanup: {:#?}\nresource:\n{}",
        report.diagnostics,
        resource.dump_text()
    );
    assert!(
        report
            .functions
            .iter()
            .find(|function| function.name.starts_with("caller_recovers_collection__"))
            .is_some_and(|function| {
                function
                    .final_collection_slots
                    .iter()
                    .all(|entry| !matches!(entry.state, CollectionSlotState::Initialized(_)))
            }),
        "caller recovery path must not retain initialized collection slots after cleanup: {:#?}",
        report.functions
    );
}

#[test]
fn source_loop_copy_drop_traversal_accepts_load_witness_without_drop_call() {
    let (module, types) = typecheck_stdlib_source(
        copy_range_drop_traversal_source(),
        "alloc/collections/vec/source_copy_range_drop_traversal.nepl",
    );
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);

    assert!(
        report.diagnostics.is_empty(),
        "Copy payload cleanup should prove initialized-range traversal from the source loop/load without requiring Drop::drop: {:#?}\nresource:\n{}",
        report.diagnostics,
        resource.dump_text()
    );
    assert!(
        report
            .functions
            .iter()
            .find(|function| function.name.starts_with("caller__"))
            .is_some_and(|function| {
                function
                    .final_collection_slots
                    .iter()
                    .all(|entry| !matches!(entry.state, CollectionSlotState::Initialized(_)))
            }),
        "caller must not retain initialized Copy collection slots after cleanup summary replay: {:#?}",
        report.functions
    );
}

#[test]
fn source_loop_non_copy_load_only_does_not_certify_drop_traversal_range() {
    let (module, types) = typecheck_stdlib_source(
        non_copy_load_only_drop_traversal_source(),
        "alloc/collections/vec/source_non_copy_load_only_drop_traversal.nepl",
    );
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    let owned_ty = types.lookup_named("LocalOwner").expect("LocalOwner type");

    assert!(
        report.diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            ResourceCheckDiagnostic::CollectionSlotRefuted {
                function,
                reason: CollectionSlotLifecycleRefutation::LiveSlotDuringStorageDealloc { slot_ty },
                ..
            } if function.starts_with("caller__") && *slot_ty == owned_ty
        )),
        "non-Copy payload load-only traversal must not certify cleanup without an actual Drop::drop witness: {:#?}\nresource:\n{}",
        report.diagnostics,
        resource.dump_text()
    );
}

#[test]
fn borrowed_storage_checks_the_overlapping_bytes_of_each_store() {
    let (declarations, _) = public_owner_collection_api_source()
        .split_once("    #intrinsic \"collection_slot_initialize_empty\"")
        .expect("the fixture declares a raw store before the slot event");
    for (first, second, overlap) in [
        ("0", "4", false),
        ("4", "0", false),
        ("0", "0", true),
        ("0", "3", true),
        ("4", "1", true),
        ("0", "offset", true),
    ] {
        // 要素の状態を宣言しない raw 書き込みだけで、二つの関数境界を通る
        // バイト変位と格納幅を検査する。転送先では引数順を変える。
        let source = format!(r#"{declarations}
fn forward %impure fn i32 impure fn &RegionToken LocalOwner impure fn LocalOwner unit \off\storage\item:
    store_initialized storage off item

pub fn write_pair %impure fn &OwnerCollection impure fn i32 impure fn LocalOwner impure fn LocalOwner i32 \collection\offset\a\b:
    let storage %&RegionToken LocalOwner field::get_ref collection "storage"
    store_initialized storage {first} a
    forward {second} storage b
    0
"#);
        let (module, types) = typecheck_stdlib_source(
            &source, "alloc/collections/vec/borrowed_store_offset.nepl",
        );
        let resource = lower_hir_module(&module, &types);
        let report = check_resource_initialized_moves(&resource, &types);
        if overlap {
            assert!(report.diagnostics.iter().any(|diagnostic| matches!(diagnostic,
                ResourceCheckDiagnostic::CellUnavailable {
                    function, operation: ResourceCheckOperation::RawMemoryStoreCell, ..
                } if function.starts_with("write_pair__")
            )), "{first} -> {second}: {:#?}", report.diagnostics);
        } else {
            assert!(report.diagnostics.is_empty(), "{first} -> {second}: {:#?}", report.diagnostics);
        }
    }
}

#[test]
fn release_requires_every_live_element_to_be_dropped_before_deallocation() {
    let (before, after) = public_owner_collection_error_recovery_source()
        .split_once("    cleanup_all storage 2\n    release_storage storage")
        .expect("the cleanup helper drops the entire initialized range before release");
    let invalid_order = [
        "    cleanup_all storage 1\n    release_storage storage",
        "    if:\n        eq 0 region_size storage\n        then:\n            cleanup_all storage 2\n        else:\n            0\n    release_storage storage",
        "    release_storage storage\n    cleanup_all storage 2",
        "    release_storage storage\n    cleanup_all storage 2\n    release_storage storage",
    ].map(|operations| format!("{before}{operations}{after}"));
    let original = public_owner_collection_error_recovery_source();
    let duplicate = original.replace(
        "    allocator::dealloc_raw raw total_size",
        "    allocator::dealloc_raw raw total_size\n    allocator::dealloc_raw raw total_size",
    );
    let unregistered = original.replace(
        "    #intrinsic \"collection_slot_initialize_empty\" <LocalOwner> storage byte_off",
        "",
    );
    let different_storage = original
        .replace("pub struct OwnerCollection:\n", "pub struct OwnerCollection:\n    other %RegionToken LocalOwner\n")
        .replace(
            "    cleanup_all storage 2",
            "    let other %&RegionToken LocalOwner field::get_ref &collection \"other\"\n    cleanup_all other 2",
        );
    let invalid = invalid_order.into_iter().chain([duplicate, unregistered, different_storage]);
    for (case, source) in invalid.enumerate() {
        let (module, types) = typecheck_stdlib_source(
            &source, "alloc/collections/vec/invalid_release_order.nepl",
        );
        let resource = lower_hir_module(&module, &types);
        let report = check_resource_initialized_moves(&resource, &types);
        for caller in ["maybe_cleanup__", "caller_recovers_collection__"] {
            assert!(report.diagnostics.iter().any(|diagnostic| matches!(diagnostic,
                ResourceCheckDiagnostic::CellUnavailable {
                    function, operation: ResourceCheckOperation::RawMemoryDeallocCell, ..
                } if function.starts_with(caller)
            )), "{caller}, case {case}: {:#?}", report.diagnostics);
        }
    }
}

#[test]
fn source_loop_drop_traversal_rejects_non_zero_start_as_full_range_proof() {
    let source = full_range_drop_traversal_source("1", "add i 1");
    let (module, types) = typecheck_stdlib_source(
        &source,
        "alloc/collections/vec/source_incomplete_drop_traversal_start.nepl",
    );
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    let owned_ty = types.lookup_named("LocalOwner").expect("LocalOwner type");

    assert!(
        report.diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            ResourceCheckDiagnostic::CollectionSlotRefuted {
                function,
                reason: CollectionSlotLifecycleRefutation::LiveSlotDuringStorageDealloc { slot_ty },
                ..
            } if function.starts_with("caller__") && *slot_ty == owned_ty
        )),
        "loop starting at 1 must not certify that every initialized slot was dropped: {:#?}\nresource:\n{}",
        report.diagnostics,
        resource.dump_text()
    );
}

#[test]
fn source_loop_drop_traversal_rejects_step_two_as_full_range_proof() {
    let source = full_range_drop_traversal_source("0", "add i 2");
    let (module, types) = typecheck_stdlib_source(
        &source,
        "alloc/collections/vec/source_incomplete_drop_traversal_step.nepl",
    );
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    let owned_ty = types.lookup_named("LocalOwner").expect("LocalOwner type");

    assert!(
        report.diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            ResourceCheckDiagnostic::CollectionSlotRefuted {
                function,
                reason: CollectionSlotLifecycleRefutation::LiveSlotDuringStorageDealloc { slot_ty },
                ..
            } if function.starts_with("caller__") && *slot_ty == owned_ty
        )),
        "loop incrementing by 2 must not certify that every initialized slot was dropped: {:#?}\nresource:\n{}",
        report.diagnostics,
        resource.dump_text()
    );
}

#[test]
fn source_loop_drop_traversal_rejects_after_witness_raw_load_as_full_range_proof() {
    let source = full_range_drop_traversal_source_with_after_drop(
        "0",
        "add i 1",
        "            let again %LocalOwner load<LocalOwner> raw\n",
    );
    let (module, types) = typecheck_stdlib_source(
        &source,
        "alloc/collections/vec/source_after_witness_raw_load.nepl",
    );
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    let owned_ty = types.lookup_named("LocalOwner").expect("LocalOwner type");

    assert!(
        report.diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            ResourceCheckDiagnostic::CollectionSlotRefuted {
                function,
                reason: CollectionSlotLifecycleRefutation::LiveSlotDuringStorageDealloc { slot_ty },
                ..
            } if function.starts_with("caller__") && *slot_ty == owned_ty
        )),
        "an extra source-level raw load after the witness drop must not certify the full initialized range: {:#?}\nresource:\n{}",
        report.diagnostics,
        resource.dump_text()
    );
}

fn full_range_drop_traversal_source(start_index: &str, increment_expr: &str) -> String {
    full_range_drop_traversal_source_with_after_drop(start_index, increment_expr, "")
}

fn full_range_drop_traversal_source_with_after_drop(
    start_index: &str,
    increment_expr: &str,
    after_drop: &str,
) -> String {
    format!(
        r#"
#indent 4
#target wasm
#no_prelude

#import "core/math" as *
#import "core/mem" as *
#import "core/mem/allocator" as allocator
#import "core/mem/internal" as *
#import "core/mem/raw" as *
#import "core/mem/types" as *
#import "core/traits/drop" as *

struct LocalOwner:
    value <i32>

impl Drop for LocalOwner:
    fn drop %impure fn &LocalOwner unit \_self:
        unit

fn cleanup_all %impure fn &RegionToken LocalOwner impure fn i32 i32 \storage\initialized_len:
    let data %MemPtr LocalOwner region_ptr storage
    let mut i %i32 {start_index}
    while lt i initialized_len:
        do:
            let byte_off %i32 mul i size_of<LocalOwner>
            let slot %MemPtr LocalOwner mem_ptr_add<LocalOwner> data byte_off
            let raw %i32 mem_ptr_addr slot
            let loaded %LocalOwner load<LocalOwner> raw
            Drop::drop &loaded
{after_drop}            set i {increment_expr}
    #intrinsic "collection_slot_drop_traversal" <LocalOwner> storage initialized_len
    0

fn caller %impure fn &RegionToken LocalOwner impure fn LocalOwner impure fn LocalOwner i32 \storage\first\second:
    let data %MemPtr LocalOwner region_ptr storage
    let raw0 %i32 mem_ptr_addr data
    let slot1 %MemPtr LocalOwner mem_ptr_add<LocalOwner> data size_of<LocalOwner>
    let raw1 %i32 mem_ptr_addr slot1
    store<LocalOwner> raw0 first
    #intrinsic "collection_slot_initialize_empty" <LocalOwner> storage 0
    store<LocalOwner> raw1 second
    #intrinsic "collection_slot_initialize_empty" <LocalOwner>:
        storage
        size_of<LocalOwner>
    cleanup_all storage 2
    let total_size %i32 region_size storage
    allocator::dealloc_raw raw0 total_size
    #intrinsic "collection_slot_storage_dealloc" <LocalOwner> storage
    0
"#
    )
}

fn copy_range_drop_traversal_source() -> &'static str {
    r#"
#indent 4
#target wasm
#no_prelude

#import "core/math" as *
#import "core/mem" as *
#import "core/mem/allocator" as allocator
#import "core/mem/internal" as *
#import "core/mem/raw" as *
#import "core/mem/types" as *

fn cleanup_all %impure fn &RegionToken i32 impure fn i32 i32 \storage\initialized_len:
    let data %MemPtr i32 region_ptr storage
    let mut i %i32 0
    while lt i initialized_len:
        do:
            let byte_off %i32 mul i size_of<i32>
            let slot %MemPtr i32 mem_ptr_add<i32> data byte_off
            let raw %i32 mem_ptr_addr slot
            let _loaded %i32 load<i32> raw
            set i add i 1
    #intrinsic "collection_slot_drop_traversal" <i32> storage initialized_len
    0

fn caller %impure fn &RegionToken i32 i32 \storage:
    let data %MemPtr i32 region_ptr storage
    let raw0 %i32 mem_ptr_addr data
    let slot1 %MemPtr i32 mem_ptr_add<i32> data size_of<i32>
    let raw1 %i32 mem_ptr_addr slot1
    store<i32> raw0 10
    #intrinsic "collection_slot_initialize_empty" <i32> storage 0
    store<i32> raw1 20
    #intrinsic "collection_slot_initialize_empty" <i32>:
        storage
        size_of<i32>
    cleanup_all storage 2
    let total_size %i32 region_size storage
    allocator::dealloc_raw raw0 total_size
    #intrinsic "collection_slot_storage_dealloc" <i32> storage
    0
"#
}

fn non_copy_load_only_drop_traversal_source() -> &'static str {
    r#"
#indent 4
#target wasm
#no_prelude

#import "core/math" as *
#import "core/mem" as *
#import "core/mem/allocator" as allocator
#import "core/mem/internal" as *
#import "core/mem/raw" as *
#import "core/mem/types" as *
#import "core/traits/drop" as *

struct LocalOwner:
    value <i32>

impl Drop for LocalOwner:
    fn drop %impure fn &LocalOwner unit \_self:
        unit

fn cleanup_all %impure fn &RegionToken LocalOwner impure fn i32 i32 \storage\initialized_len:
    let data %MemPtr LocalOwner region_ptr storage
    let mut i %i32 0
    while lt i initialized_len:
        do:
            let byte_off %i32 mul i size_of<LocalOwner>
            let slot %MemPtr LocalOwner mem_ptr_add<LocalOwner> data byte_off
            let raw %i32 mem_ptr_addr slot
            let _loaded %LocalOwner load<LocalOwner> raw
            set i add i 1
    #intrinsic "collection_slot_drop_traversal" <LocalOwner> storage initialized_len
    0

fn caller %impure fn &RegionToken LocalOwner impure fn LocalOwner impure fn LocalOwner i32 \storage\first\second:
    let data %MemPtr LocalOwner region_ptr storage
    let raw0 %i32 mem_ptr_addr data
    let slot1 %MemPtr LocalOwner mem_ptr_add<LocalOwner> data size_of<LocalOwner>
    let raw1 %i32 mem_ptr_addr slot1
    store<LocalOwner> raw0 first
    #intrinsic "collection_slot_initialize_empty" <LocalOwner> storage 0
    store<LocalOwner> raw1 second
    #intrinsic "collection_slot_initialize_empty" <LocalOwner>:
        storage
        size_of<LocalOwner>
    cleanup_all storage 2
    let total_size %i32 region_size storage
    allocator::dealloc_raw raw0 total_size
    #intrinsic "collection_slot_storage_dealloc" <LocalOwner> storage
    0
"#
}

fn public_owner_collection_api_source() -> &'static str {
    r#"
#indent 4
#target wasm
#no_prelude

#import "core/field" as field
#import "core/math" as *
#import "core/mem" as *
#import "core/mem/allocator" as allocator
#import "core/mem/internal" as *
#import "core/mem/raw" as *
#import "core/mem/types" as *
#import "core/traits/drop" as *

struct LocalOwner:
    value <i32>

impl Drop for LocalOwner:
    fn drop %impure fn &LocalOwner unit \_self:
        unit

pub struct OwnerCollection:
    storage <RegionToken<LocalOwner>>
    initialized_len <i32>

fn store_initialized %impure fn &RegionToken LocalOwner impure fn i32 impure fn LocalOwner unit \storage\byte_off\item:
    let data %MemPtr LocalOwner region_ptr storage
    let slot %MemPtr LocalOwner mem_ptr_add<LocalOwner> data byte_off
    let raw %i32 mem_ptr_addr slot
    store<LocalOwner> raw item
    #intrinsic "collection_slot_initialize_empty" <LocalOwner> storage byte_off

fn release_storage %impure fn &RegionToken LocalOwner unit \storage:
    let data %MemPtr LocalOwner region_ptr storage
    let raw %i32 mem_ptr_addr data
    let total_size %i32 region_size storage
    allocator::dealloc_raw raw total_size
    #intrinsic "collection_slot_storage_dealloc" <LocalOwner> storage

fn cleanup_all %impure fn &RegionToken LocalOwner impure fn i32 i32 \storage\initialized_len:
    let data %MemPtr LocalOwner region_ptr storage
    let mut i %i32 0
    while lt i initialized_len:
        do:
            let byte_off %i32 mul i size_of<LocalOwner>
            let slot %MemPtr LocalOwner mem_ptr_add<LocalOwner> data byte_off
            let raw %i32 mem_ptr_addr slot
            let loaded %LocalOwner load<LocalOwner> raw
            Drop::drop &loaded
            set i add i 1
    #intrinsic "collection_slot_drop_traversal" <LocalOwner> storage initialized_len
    0

pub fn public_collection_cleanup %impure fn &OwnerCollection impure fn LocalOwner impure fn LocalOwner i32 \collection\first\second:
    let storage %&RegionToken LocalOwner field::get_ref collection "storage"
    store_initialized storage 0 first
    store_initialized storage size_of<LocalOwner> second
    cleanup_all storage 2
    release_storage storage
    0
"#
}

fn public_owner_collection_error_recovery_source() -> &'static str {
    r#"
#indent 4
#target wasm
#no_prelude

#import "core/field" as field
#import "core/math" as *
#import "core/mem" as *
#import "core/mem/allocator" as allocator
#import "core/mem/internal" as *
#import "core/mem/raw" as *
#import "core/mem/types" as *
#import "core/result" as *
#import "core/traits/drop" as *

struct LocalOwner:
    value <i32>

impl Drop for LocalOwner:
    fn drop %impure fn &LocalOwner unit \_self:
        unit

pub struct OwnerCollection:
    storage <RegionToken<LocalOwner>>
    initialized_len <i32>

fn store_initialized %impure fn &RegionToken LocalOwner impure fn i32 impure fn LocalOwner unit \storage\byte_off\item:
    let data %MemPtr LocalOwner region_ptr storage
    let slot %MemPtr LocalOwner mem_ptr_add<LocalOwner> data byte_off
    let raw %i32 mem_ptr_addr slot
    store<LocalOwner> raw item
    #intrinsic "collection_slot_initialize_empty" <LocalOwner> storage byte_off

fn initialize_collection %impure fn &OwnerCollection impure fn LocalOwner impure fn LocalOwner unit \collection\first\second:
    let storage %&RegionToken LocalOwner field::get_ref collection "storage"
    store_initialized storage 0 first
    store_initialized storage size_of<LocalOwner> second

fn cleanup_all %impure fn &RegionToken LocalOwner impure fn i32 i32 \storage\initialized_len:
    let data %MemPtr LocalOwner region_ptr storage
    let mut i %i32 0
    while lt i initialized_len:
        do:
            let byte_off %i32 mul i size_of<LocalOwner>
            let slot %MemPtr LocalOwner mem_ptr_add<LocalOwner> data byte_off
            let raw %i32 mem_ptr_addr slot
            let loaded %LocalOwner load<LocalOwner> raw
            Drop::drop &loaded
            set i add i 1
    #intrinsic "collection_slot_drop_traversal" <LocalOwner> storage initialized_len
    0

fn release_storage %impure fn &RegionToken LocalOwner unit \storage:
    let data %MemPtr LocalOwner region_ptr storage
    let raw %i32 mem_ptr_addr data
    let total_size %i32 region_size storage
    allocator::dealloc_raw raw total_size
    #intrinsic "collection_slot_storage_dealloc" <LocalOwner> storage

fn cleanup_collection %impure fn OwnerCollection i32 \collection:
    let storage %&RegionToken LocalOwner field::get_ref &collection "storage"
    cleanup_all storage 2
    release_storage storage
    0

pub fn maybe_cleanup %impure fn OwnerCollection impure fn bool impure fn LocalOwner impure fn LocalOwner Result i32 OwnerCollection \collection\should_fail\first\second:
    initialize_collection &collection first second
    if:
        should_fail
        then:
            Result::Err<i32, OwnerCollection> collection
        else:
            let status %i32 cleanup_collection collection
            Result::Ok<i32, OwnerCollection> status

fn caller_recovers_collection %impure fn OwnerCollection impure fn LocalOwner impure fn LocalOwner i32 \collection\first\second:
    match maybe_cleanup collection true first second:
        Result::Ok status:
            status
        Result::Err recovered:
            cleanup_collection recovered
"#
}

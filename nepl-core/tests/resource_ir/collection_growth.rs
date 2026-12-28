use super::*;

#[test]
fn reallocation_forwards_only_the_initialized_slots_of_the_selected_owner() {
    let source = r#"
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/raw" as *
#import "core/mem/types" as *
#import "core/result" as *

struct Item:
    value %i32

fn add_item %fn &RegionToken Item fn Item unit \storage\payload:
    let data %MemPtr Item region_ptr storage
    store mem_ptr_addr data payload
    #intrinsic "collection_slot_initialize_empty" <Item> storage 0

fn take_item %fn &RegionToken Item Item \storage:
    let data %MemPtr Item region_ptr storage
    let loaded %Item load mem_ptr_addr data
    #intrinsic "collection_slot_move_out" <Item> storage 0
    loaded

fn inspect %fn &RegionToken Item fn i32 unit \storage\offset:
    let slot %&Item:
        #intrinsic "collection_slot_borrow_ref" <Item> storage offset

fn grow %fn RegionToken Item fn i32 Result RegionToken Item RegionReallocError Item \region\size:
    match realloc_region_bytes_keep region size:
        Result::Ok grown:
            Result::Ok grown
        Result::Err e:
            Result::Err e

fn valid %fn Item Item \x:
    let data %RegionToken Item unwrap_ok alloc_region 1
    add_item &data x
    let more unwrap_ok grow data 8
    inspect &more 0
    let out take_item &more
    unwrap_ok dealloc_region more
    out

fn failure %fn Item Item \x:
    let data %RegionToken Item unwrap_ok alloc_region 1
    add_item &data x
    let err unwrap_err grow data 0
    let old region_realloc_error_region err
    inspect &old 0
    let out take_item &old
    unwrap_ok dealloc_region old
    out

fn empty %fn void unit \void:
    let data %RegionToken Item unwrap_ok alloc_region 1
    let more unwrap_ok grow data 8
    inspect &more 0
    unwrap_ok dealloc_region more

fn moved %fn Item Item \x:
    let data %RegionToken Item unwrap_ok alloc_region 1
    add_item &data x
    let taken take_item &data
    let more unwrap_ok grow data 8
    inspect &more 0
    unwrap_ok dealloc_region more
    taken

fn outside %fn Item Item \x:
    let data %RegionToken Item unwrap_ok alloc_region 1
    add_item &data x
    let more unwrap_ok grow data 8
    inspect &more 4
    let out take_item &more
    unwrap_ok dealloc_region more
    out

fn main %fn void i32 \void:
    let _ valid Item 1
    let _ failure Item 2
    empty
    let _ moved Item 3
    let _ outside Item 4
    42
"#;
    let (module, mut types) = typecheck_resource_stdlib_source(
        source,
        "alloc/collections/vec/collection_growth.nepl",
        CompileTarget::Wasm,
    );
    let module = nepl_core::monomorphize::monomorphize(&mut types, module).module;
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    let mut rejected = BTreeSet::new();
    for diagnostic in &report.diagnostics {
        let ResourceCheckDiagnostic::CollectionSlotRefuted {
            function,
            target,
            reason:
                CollectionSlotLifecycleRefutation::Unavailable {
                    operation: CollectionSlotLifecycleOp::BorrowRead,
                    state,
                },
            ..
        } = diagnostic
        else {
            panic!("unexpected reallocation diagnostic: {diagnostic:#?}");
        };
        let name = function.split("__").next().unwrap();
        match (name, state) {
            ("moved", CollectionSlotState::Moved(ty)) => {
                let item = types.lookup_named("Item").expect("Item type");
                assert!(types.same_type(*ty, item), "{diagnostic:#?}");
            }
            ("empty" | "outside", CollectionSlotState::Uninitialized) => {}
            _ => panic!("unexpected slot state: {diagnostic:#?}"),
        }
        let offset = if name == "outside" { 4 } else { 0 };
        assert!(
            target.projections.ends_with(&[
                PlaceProjection::StorageOffset(ResourceOffset::Known(offset)),
                PlaceProjection::Deref,
            ]),
            "{diagnostic:#?}"
        );
        assert!(
            rejected.insert(name),
            "duplicate diagnostic: {diagnostic:#?}"
        );
    }
    assert_eq!(rejected, BTreeSet::from(["empty", "moved", "outside"]));
}

#[test]
fn vec_tail_updates_preserve_symbolic_index_and_cleanup_through_branch_joins() {
    let source = r#"
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/traits/drop" as *

struct Item:
    rank %i32

impl Drop for Item:
    fn drop %impure fn &Item unit \_:
        unit

fn fresh %impure fn Vec Item unit \v:
    free clear unwrap_ok push v Item 5

fn after_drop %impure fn Vec Item unit \v:
    free unwrap_ok push drop_last v Item 5

fn drop_clear %impure fn Vec Item unit \v:
    free clear drop_last v

fn clear_again %impure fn Vec Item unit \v:
    free clear unwrap_ok push clear v Item 5

fn drop_push_clear %impure fn Vec Item unit \v:
    free clear unwrap_ok push drop_last v Item 5

fn first_allocation %impure fn void unit \void:
    fresh %Vec Item unwrap_ok with_capacity 0

fn reallocation %impure fn void unit \void:
    let storage %Vec Item unwrap_ok with_capacity 1
    fresh unwrap_ok push storage Item 1

fn main %impure fn void i32 \void:
    fresh %Vec Item unwrap_ok new
    first_allocation
    reallocation
    after_drop %Vec Item unwrap_ok new
    drop_clear %Vec Item unwrap_ok new
    clear_again %Vec Item unwrap_ok new
    drop_push_clear %Vec Item unwrap_ok new
    42
"#;
    let (module, types) = monomorphize_resource_source(source);
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
}

#[test]
fn dropping_the_tail_of_an_empty_vec_preserves_ownership() {
    let source = r#"
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/result" as *
#import "core/traits/drop" as *

struct Item:
    value %i32

impl Drop for Item:
    fn drop %impure fn &Item unit \_:
        unit

fn nested %impure fn void unit \void:
    let items %Vec Item unwrap_ok new
    let one unwrap_ok push items Item 5
    let empty drop_last drop_last one
    free unwrap_ok push empty Item 8

fn separate %impure fn void unit \void:
    let items %Vec Item unwrap_ok with_capacity 1
    let one unwrap_ok push items Item 5
    let first drop_last one
    let second drop_last first
    free second

fn several %impure fn void unit \void:
    let items %Vec Item unwrap_ok with_capacity 3
    let one unwrap_ok push items Item 1
    let two unwrap_ok push one Item 2
    let three unwrap_ok push two Item 3
    free drop_last drop_last drop_last drop_last three

fn main %impure fn void i32 \void:
    several
    nested
    separate
    let items %Vec Item unwrap_ok with_capacity 0
    free drop_last drop_last items
    0
"#;
    let (module, types) = monomorphize_resource_source(source);
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
}

#[test]
fn a_cached_slot_check_distinguishes_empty_live_and_already_dropped_elements() {
    use nepl_core::resource::{
        check_resource_initialized_moves_with_summary_cache, ResourceSummaryValueCache,
        ResourceSummaryValueCacheContext,
    };

    let source = r#"
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/raw" as *
#import "core/mem/types" as *
#import "core/result" as *
#import "core/traits/drop" as *

struct Item:
    value %i32

impl Drop for Item:
    fn drop %impure fn &Item unit \_:
        unit

fn store_item %fn &RegionToken Item fn Item unit \storage\payload:
    let data %MemPtr Item region_ptr storage
    store mem_ptr_addr data payload
    #intrinsic "collection_slot_initialize_empty" <Item> storage 0

fn drop_item %impure fn &RegionToken Item unit \storage:
    let data %MemPtr Item region_ptr storage
    let loaded %Item load mem_ptr_addr data
    Drop::drop &loaded
    #intrinsic "collection_slot_drop_initialized" <Item> storage 0

fn prepare %impure fn &RegionToken Item unit \storage:
    store_item storage Item 7

fn main %impure fn void i32 \void:
    let region %RegionToken Item unwrap_ok alloc_region 1
    prepare &region
    drop_item &region
    unwrap_ok dealloc_region region
    0
"#;
    let mut cache = ResourceSummaryValueCache::new();
    #[derive(Debug)]
    enum Expected {
        Live,
        Uninitialized,
        Dropped,
    }
    let initialize = "store_item storage Item 7";
    // 呼び出し側の本文と関数の型を固定し、呼び出し先の初期化状態だけを変更する。
    for (body, expected) in [
        (initialize, Expected::Live),
        (initialize, Expected::Live),
        ("unit", Expected::Uninitialized),
        (
            "store_item storage Item 7\n    drop_item storage",
            Expected::Dropped,
        ),
        (initialize, Expected::Live),
    ] {
        let (module, mut types) = typecheck_resource_stdlib_source(
            &source.replace(initialize, body),
            "alloc/collections/vec/slot_status.nepl",
            CompileTarget::Wasm,
        );
        let module = nepl_core::monomorphize::monomorphize(&mut types, module).module;
        let resource = lower_hir_module(&module, &types);
        let mut context = ResourceSummaryValueCacheContext::new(7);
        for function in &resource.functions {
            context.insert_source_policy_hash(function.span.file_id, 1);
        }
        let report = check_resource_initialized_moves_with_summary_cache(
            &resource, &types, &mut cache, &context,
        );
        assert_eq!(
            report.diagnostics,
            check_resource_initialized_moves(&resource, &types).diagnostics,
            "prepare body: {body}"
        );
        match (expected, report.diagnostics.as_slice()) {
            (Expected::Live, []) => {}
            (
                reason,
                [ResourceCheckDiagnostic::CollectionSlotRefuted {
                    function,
                    reason:
                        CollectionSlotLifecycleRefutation::Unavailable {
                            operation: CollectionSlotLifecycleOp::DropInitialized,
                            state,
                        },
                    ..
                }],
            ) => {
                assert!(function.starts_with("main__"), "{function}");
                let item = types.lookup_named("Item").unwrap();
                match (&reason, state) {
                    (Expected::Uninitialized, CollectionSlotState::Uninitialized) => {}
                    (Expected::Dropped, CollectionSlotState::Dropped(ty))
                        if types.same_type(*ty, item) => {}
                    _ => panic!("unexpected state for {reason:?}: {state:?}"),
                }
            }
            _ => panic!(
                "prepare body: {body}, diagnostics: {:#?}",
                report.diagnostics
            ),
        }
    }
    assert!(
        cache
            .stats()
            .resource_summary_value_initialized_function_check_plan_skip_functions
            > 0
    );
}

#[test]
fn a_certified_traversal_checks_the_entire_initialized_input_before_drop() {
    let source = r#"
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/raw" as *
#import "core/mem/types" as *
#import "core/result" as *
#import "core/traits/drop" as *
#import "core/math/i32" as *

struct Item:
    value %i32

impl Drop for Item:
    fn drop %impure fn &Item unit \_:
        unit

fn write_item %fn &RegionToken Item fn i32 fn Item unit \storage\off\payload:
    let data %MemPtr Item region_ptr storage
    let slot %MemPtr Item mem_ptr_add data off
    store mem_ptr_addr slot payload
    #intrinsic "collection_slot_initialize_empty" <Item> storage off

fn clear_region %impure fn &RegionToken Item impure fn i32 unit \storage\n:
    let data %MemPtr Item region_ptr storage
    let mut i %i32 0
    while lt i n:
        do:
            let byte_off %i32 mul i size_of %Item
            let slot %MemPtr Item mem_ptr_add data byte_off
            let raw %i32 mem_ptr_addr slot
            let value %Item load raw
            Drop::drop &value
            set i add i 1
    #intrinsic "collection_slot_drop_traversal" <Item> storage n

fn zero_input %impure fn void unit \void:
    let region %RegionToken Item unwrap_ok alloc_region 2
    clear_region &region 0
    unwrap_ok dealloc_region region

fn one_input %impure fn void unit \void:
    let region %RegionToken Item unwrap_ok alloc_region 2
    write_item &region 0 Item 7
    clear_region &region 1
    unwrap_ok dealloc_region region

fn full_input %impure fn void unit \void:
    let region %RegionToken Item unwrap_ok alloc_region 2
    write_item &region 0 Item 7
    write_item &region 4 Item 8
    clear_region &region 2
    unwrap_ok dealloc_region region

fn empty_input %impure fn void unit \void:
    let region %RegionToken Item unwrap_ok alloc_region 2
    clear_region &region 1
    unwrap_ok dealloc_region region

fn hole_input %impure fn void unit \void:
    let region %RegionToken Item unwrap_ok alloc_region 2
    write_item &region 4 Item 7
    clear_region &region 2
    unwrap_ok dealloc_region region

fn partial_input %impure fn void unit \void:
    let region %RegionToken Item unwrap_ok alloc_region 2
    write_item &region 0 Item 7
    clear_region &region 2
    unwrap_ok dealloc_region region

fn twice_input %impure fn void unit \void:
    let region %RegionToken Item unwrap_ok alloc_region 2
    write_item &region 0 Item 7
    clear_region &region 1
    clear_region &region 1
    unwrap_ok dealloc_region region

fn through %impure fn &RegionToken Item impure fn i32 unit \s\n:
    clear_region s n

fn empty_dynamic %impure fn i32 unit \n:
    let region %RegionToken Item unwrap_ok alloc_region 2
    clear_region &region n
    unwrap_ok dealloc_region region

fn empty_forwarded %impure fn i32 unit \n:
    let region %RegionToken Item unwrap_ok alloc_region 2
    through &region n
    unwrap_ok dealloc_region region

fn hidden_length %impure fn &RegionToken Item impure fn i32 unit \storage\n:
    clear_region storage mul n 2

fn hidden_input %impure fn void unit \void:
    let region %RegionToken Item unwrap_ok alloc_region 2
    hidden_length &region 1
    unwrap_ok dealloc_region region

fn same_storage %impure fn RegionToken Item RegionToken Item \storage:
    storage

fn hidden_transfer %impure fn i32 unit \n:
    let region %RegionToken Item unwrap_ok alloc_region 2
    let transferred same_storage region
    clear_region &transferred n
    unwrap_ok dealloc_region transferred

fn main %impure fn void i32 \void:
    empty_dynamic 2
    empty_forwarded 1
    hidden_input
    hidden_transfer 1
    zero_input
    one_input
    full_input
    empty_input
    hole_input
    partial_input
    twice_input
    0
"#;
    let (module, mut types) = typecheck_resource_stdlib_source(
        source,
        "alloc/collections/vec/traversal.nepl",
        CompileTarget::Wasm,
    );
    let module = nepl_core::monomorphize::monomorphize(&mut types, module).module;
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    let item = types.lookup_named("Item").unwrap();
    let mut rejected = BTreeSet::new();
    for diagnostic in &report.diagnostics {
        let ResourceCheckDiagnostic::CollectionSlotRefuted { function, reason, .. } = diagnostic else {
            panic!("unexpected traversal diagnostic: {diagnostic:#?}");
        };
        let name = function.split("__").next().unwrap();
        match (name, reason) {
            ("empty_input" | "hole_input" | "partial_input" | "empty_dynamic"
                | "empty_forwarded" | "hidden_length" | "hidden_transfer",
                CollectionSlotLifecycleRefutation::RangeProofRequired {
                    operation: CollectionSlotLifecycleOp::DropTraversal,
                    slot_ty: Some(ty),
                }) if types.same_type(*ty, item) => {}
            ("twice_input", CollectionSlotLifecycleRefutation::Unavailable {
                operation: CollectionSlotLifecycleOp::DropTraversal,
                state: CollectionSlotState::Dropped(ty),
            }) if types.same_type(*ty, item) => {}
            _ => panic!("unexpected traversal failure: {diagnostic:#?}"),
        }
        assert!(rejected.insert(name), "duplicate diagnostic: {diagnostic:#?}");
    }
    assert_eq!(rejected, BTreeSet::from([
        "empty_input", "hole_input", "partial_input", "twice_input",
        "empty_dynamic", "empty_forwarded", "hidden_length", "hidden_transfer",
    ]));
}

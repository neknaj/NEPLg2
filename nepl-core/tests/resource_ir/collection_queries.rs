use super::*;

#[test]
fn skip_slot_access_only_when_loop_entry_is_impossible() {
    let source = r#"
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

fn inspect %fn &RegionToken Item fn i32 fn i32 unit \storage\n\offset:
    let mut i 0
    while lt i n:
        do:
            let slot %&Item:
                #intrinsic "collection_slot_borrow_ref" <Item> (storage, offset)
            set i add i 1

fn forward %fn &RegionToken Item unit \storage:
    inspect storage 0 0

fn empty %fn void unit \void:
    let storage %RegionToken Item unwrap_ok alloc_region 1
    inspect &storage 0 0
    forward &storage
    unwrap_ok dealloc_region storage

fn nonempty %fn void unit \void:
    let storage %RegionToken Item unwrap_ok alloc_region 1
    inspect &storage 1 0
    unwrap_ok dealloc_region storage

fn unknown %fn i32 unit \n:
    let storage %RegionToken Item unwrap_ok alloc_region 1
    inspect &storage n 0
    unwrap_ok dealloc_region storage

fn insert_item %fn &RegionToken Item fn Item unit \storage\payload:
    let data %MemPtr Item region_ptr storage
    store (mem_ptr_addr data) payload
    #intrinsic "collection_slot_initialize_empty" <Item> (storage, 0)

fn take_item %fn &RegionToken Item Item \storage:
    let data %MemPtr Item region_ptr storage
    let loaded %Item load mem_ptr_addr data
    #intrinsic "collection_slot_move_out" <Item> (storage, 0)
    loaded

fn valid %fn Item Item \payload:
    let storage %RegionToken Item unwrap_ok alloc_region 1
    insert_item &storage payload
    inspect &storage 1 0
    let loaded take_item &storage
    inspect &storage 0 0
    unwrap_ok dealloc_region storage
    loaded

fn moved %fn Item Item \payload:
    let storage %RegionToken Item unwrap_ok alloc_region 1
    insert_item &storage payload
    let loaded take_item &storage
    inspect &storage 1 0
    unwrap_ok dealloc_region storage
    loaded

fn outside %fn Item Item \payload:
    let storage %RegionToken Item unwrap_ok alloc_region 1
    insert_item &storage payload
    inspect &storage 1 size_of %Item
    let loaded take_item &storage
    unwrap_ok dealloc_region storage
    loaded

fn shifted %fn &RegionToken Item fn i32 unit \storage\n:
    let mut i -1
    while lt i n:
        do:
            let slot %&Item:
                #intrinsic "collection_slot_borrow_ref" <Item> (storage, 0)
            set i add i 1

fn nonzero_start %fn void unit \void:
    let storage %RegionToken Item unwrap_ok alloc_region 1
    shifted &storage 0
    unwrap_ok dealloc_region storage

fn either %fn &RegionToken Item fn i32 unit \storage\n:
    let mut i 0
    while or (lt i n) (eq i 0):
        do:
            let slot %&Item:
                #intrinsic "collection_slot_borrow_ref" <Item> (storage, 0)
            set i add i 1

fn disjunction %fn void unit \void:
    let storage %RegionToken Item unwrap_ok alloc_region 1
    either &storage 0
    unwrap_ok dealloc_region storage
"#;
    let (module, types) = typecheck_resource_stdlib_source(
        source,
        "alloc/collections/vec/loop_entry.nepl",
        CompileTarget::Wasm,
    );
    let item = types.lookup_named("Item").expect("Item type");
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
            panic!("unexpected loop diagnostic: {diagnostic:#?}");
        };
        let name = function.split("__").next().unwrap();
        let expected_state = match name {
            "moved" => CollectionSlotState::Moved(item),
            _ => CollectionSlotState::Uninitialized,
        };
        assert_eq!(*state, expected_state, "{diagnostic:#?}");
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
    assert_eq!(
        rejected,
        BTreeSet::from([
            "disjunction",
            "moved",
            "nonempty",
            "nonzero_start",
            "outside",
            "unknown"
        ]),
        "{:#?}",
        report.diagnostics
    );
}

#[test]
fn keep_slot_borrow_live_until_the_last_observer_use() {
    let source = r#"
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

fn insert_item %fn &RegionToken Item fn Item unit \storage\payload:
    let data %MemPtr Item region_ptr storage
    store (mem_ptr_addr data) payload
    #intrinsic "collection_slot_initialize_empty" <Item> (storage, 0)

fn take_item %fn &RegionToken Item Item \storage:
    let data %MemPtr Item region_ptr storage
    let loaded %Item load mem_ptr_addr data
    #intrinsic "collection_slot_move_out" <Item> (storage, 0)
    loaded

fn observe %fn &Item unit \_:
    unit

fn borrowed %fn &RegionToken Item fn Item Item \storage\payload:
    insert_item storage payload
    let slot %&Item:
        #intrinsic "collection_slot_borrow_ref" <Item> (storage, 0)
    let loaded take_item storage
    observe slot
    loaded

fn direct %fn &RegionToken Item fn Item Item \storage\payload:
    insert_item storage payload
    let slot %&Item:
        #intrinsic "collection_slot_borrow_ref" <Item> (storage, 0)
    let data %MemPtr Item region_ptr storage
    let loaded %Item load mem_ptr_addr data
    #intrinsic "collection_slot_move_out" <Item> (storage, 0)
    observe slot
    loaded

fn shared %fn &RegionToken Item fn Item Item \storage\payload:
    insert_item storage payload
    let slot %&Item:
        #intrinsic "collection_slot_borrow_ref" <Item> (storage, 0)
    observe slot
    take_item storage

fn take_next %fn &RegionToken Item Item \storage:
    let data %MemPtr Item region_ptr storage
    let loaded %Item load add (mem_ptr_addr data) 4
    #intrinsic "collection_slot_move_out" <Item> (storage, 4)
    loaded

fn other_slot %fn &RegionToken Item Item \storage:
    let slot %&Item:
        #intrinsic "collection_slot_borrow_ref" <Item> (storage, 0)
    let loaded take_next storage
    observe slot
    loaded

fn other_region %fn &RegionToken Item fn &RegionToken Item Item \left\right:
    let slot %&Item:
        #intrinsic "collection_slot_borrow_ref" <Item> (left, 0)
    let loaded take_item right
    observe slot
    loaded

fn forward %fn &RegionToken Item Item \storage:
    take_item storage

fn forwarded %fn &RegionToken Item Item \storage:
    let slot %&Item:
        #intrinsic "collection_slot_borrow_ref" <Item> (storage, 0)
    let loaded forward storage
    observe slot
    loaded

fn indirect %fn &RegionToken Item Item \storage:
    let slot %&Item:
        #intrinsic "collection_slot_borrow_ref" <Item> (storage, 0)
    let callback %fn &RegionToken Item Item @take_item
    let loaded callback storage
    observe slot
    loaded

fn two_reads %fn &RegionToken Item Item \storage:
    let first %&Item:
        #intrinsic "collection_slot_borrow_ref" <Item> (storage, 0)
    let second %&Item:
        #intrinsic "collection_slot_borrow_ref" <Item> (storage, 0)
    observe first
    observe second
    take_item storage
"#;
    let (module, types) = typecheck_resource_stdlib_source(
        source,
        "alloc/collections/vec/observer_lifetime.nepl",
        CompileTarget::Wasm,
    );
    let resource = lower_hir_module(&module, &types);
    let init = check_resource_initialized_moves(&resource, &types);
    assert!(init.diagnostics.is_empty(), "{:#?}", init.diagnostics);
    let report = check_resource_borrow_lifetimes(&resource, &types);
    let mut rejected = BTreeSet::new();
    for diagnostic in &report.diagnostics {
        let ResourceBorrowDiagnostic::BorrowConflict {
            function,
            operation: ResourceBorrowOperation::Move,
            place,
            active: BorrowState::Shared { .. },
            ..
        } = diagnostic
        else {
            panic!("unexpected borrow diagnostic: {diagnostic:#?}");
        };
        let name = function.split("__").next().unwrap();
        assert!(
            place.projections.ends_with(&[
                PlaceProjection::StorageOffset(ResourceOffset::Known(0)),
                PlaceProjection::Deref,
            ]),
            "{diagnostic:#?}"
        );
        assert!(
            rejected.insert(name),
            "duplicate diagnostic: {diagnostic:#?}"
        );
    }
    assert_eq!(
        rejected,
        BTreeSet::from(["borrowed", "direct", "forwarded", "indirect"]),
        "{:#?}",
        report.diagnostics
    );
}

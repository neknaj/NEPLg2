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
    store (mem_ptr_addr data) payload
    #intrinsic "collection_slot_initialize_empty" <Item> (storage, 0)

fn take_item %fn &RegionToken Item Item \storage:
    let data %MemPtr Item region_ptr storage
    let loaded %Item load mem_ptr_addr data
    #intrinsic "collection_slot_move_out" <Item> (storage, 0)
    loaded

fn inspect %fn &RegionToken Item fn i32 unit \storage\offset:
    let slot %&Item:
        #intrinsic "collection_slot_borrow_ref" <Item> (storage, offset)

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
    let _ valid (Item 1)
    let _ failure (Item 2)
    empty
    let _ moved (Item 3)
    let _ outside (Item 4)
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
    free clear unwrap_ok push v (Item 5)

fn after_drop %impure fn Vec Item unit \v:
    free unwrap_ok push (drop_last v) (Item 5)

fn drop_clear %impure fn Vec Item unit \v:
    free clear drop_last v

fn clear_again %impure fn Vec Item unit \v:
    free clear unwrap_ok push (clear v) (Item 5)

fn drop_push_clear %impure fn Vec Item unit \v:
    free clear unwrap_ok push (drop_last v) (Item 5)

fn main %impure fn void i32 \void:
    fresh unwrap_ok new<Item>
    after_drop unwrap_ok new<Item>
    drop_clear unwrap_ok new<Item>
    clear_again unwrap_ok new<Item>
    drop_push_clear unwrap_ok new<Item>
    42
"#;
    let (module, types) = monomorphize_resource_source(source);
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
}

use alloc::string::String;

use super::collection_slot_lifecycle::{
    CollectionSlotLifecycleEvent, CollectionSlotLifecycleOp, CollectionSlotLifecycleRefutation,
    CollectionSlotState,
};
use super::collection_slot_state_table::{CollectionSlotStateTable, CollectionSlotTableRefutation};
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, PlaceProjection, ResourceId, ResourceOffset};
use crate::types::{TypeCtx, TypeId};
use alloc::boxed::Box;
use alloc::vec;

fn test_types() -> (TypeCtx, TypeId) {
    let types = TypeCtx::new();
    let owned = types.i32();
    (types, owned)
}

fn source_storage(ty: TypeId) -> Place {
    Place::local(String::from("source"), ty)
}

fn target_storage(ty: TypeId) -> Place {
    Place::local(String::from("target"), ty)
}

fn source_slot(storage_ty: TypeId, index: usize, ty: TypeId) -> Place {
    source_storage(storage_ty).with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(index)),
        ty,
    )
}

fn target_slot(storage_ty: TypeId, index: usize, ty: TypeId) -> Place {
    target_storage(storage_ty).with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(index)),
        ty,
    )
}

fn temporary_storage(id: usize, ty: TypeId) -> Place {
    Place::temporary(ResourceId(id), ty)
}

fn owner(name: &str, ty: TypeId) -> Place {
    Place::local(String::from(name), ty)
}

fn field(place: &Place, index: usize, offset_bytes: usize, ty: TypeId) -> Place {
    place.clone().with_projection(
        PlaceProjection::Field {
            index,
            offset_bytes,
        },
        ty,
    )
}

fn symbolic_slot(storage: &Place, offset_place: Place, ty: TypeId) -> Place {
    storage
        .clone()
        .with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Symbolic {
                place: Box::new(offset_place),
            }),
            ty,
        )
        .with_projection(PlaceProjection::Deref, ty)
}

#[test]
fn transfer_storage_prefix_moves_release_marker_to_target() {
    let (types, owned) = test_types();
    let mut table = CollectionSlotStateTable::new();
    let slot0 = source_slot(owned, 0, owned);
    table
        .apply_slot_event(
            &types,
            &slot0,
            CollectionSlotLifecycleEvent::InitializeEmpty { value_ty: owned },
        )
        .expect("slot should initialize");
    table
        .apply_slot_event(
            &types,
            &slot0,
            CollectionSlotLifecycleEvent::DropInitialized { expected_ty: owned },
        )
        .expect("slot should be vacant before storage release");
    table
        .release_storage(&source_storage(owned))
        .expect("released storage marker should be recorded");

    table
        .transfer_storage_prefix(&source_storage(owned), &target_storage(owned))
        .expect("released marker should transfer with moved storage owner");

    assert_eq!(table.state(&slot0), CollectionSlotState::Uninitialized);
    assert_eq!(
        table.state(&target_slot(owned, 0, owned)),
        CollectionSlotState::Released
    );
    assert_eq!(
        table.apply_slot_event(
            &types,
            &target_slot(owned, 0, owned),
            CollectionSlotLifecycleEvent::InitializeEmpty { value_ty: owned },
        ),
        Err(CollectionSlotTableRefutation {
            slot: target_slot(owned, 0, owned),
            reason: CollectionSlotLifecycleRefutation::Unavailable {
                operation: CollectionSlotLifecycleOp::InitializeEmpty,
                state: CollectionSlotState::Released,
            },
        })
    );
}

#[test]
fn moved_slot_state_matches_stable_origin_queries() {
    let (types, owned) = test_types();
    let mut table = CollectionSlotStateTable::new();
    let source = source_storage(owned);
    let temporary = temporary_storage(1, owned);
    let slot0 = source_slot(owned, 0, owned);
    let mut aliases = RawCellAddressAliases::default();

    table
        .apply_slot_event(
            &types,
            &slot0,
            CollectionSlotLifecycleEvent::InitializeEmpty { value_ty: owned },
        )
        .expect("slot should initialize under the stable owner");
    aliases.record_raw_address_view_origin(&source, &temporary);
    let input = super::summary_projection::SummaryPlace {
        parameter_index: 0, suffix: vec![], ty: owned,
    };
    table.storage_inputs.push((source.clone(), input.clone()));
    table
        .transfer_storage_prefix_with_aliases(&source, &temporary, &aliases)
        .expect("slot state follows the moved owner value");

    assert_eq!(table.storage_inputs, vec![(temporary.clone(), input)]);
    assert_eq!(
        table.state_with_aliases(&slot0, &aliases),
        CollectionSlotState::Initialized(owned),
        "state lookup must be symmetric: a temporary view with a stable origin is the same collection slot"
    );
}

#[test]
fn storage_transfer_preserves_historical_index_when_new_len_is_offset() {
    let (types, owned) = test_types();
    let source_owner = owner("source_owner", owned);
    let target_owner = owner("target_owner", owned);
    let source_len = field(&source_owner, 0, 0, owned);
    let target_len = field(&target_owner, 0, 0, owned);
    let source_storage = field(&source_owner, 3, 12, owned);
    let target_storage = field(&target_owner, 3, 12, owned);
    let old_tail = symbolic_slot(&source_storage, source_len.clone(), owned);
    let moved_old_tail = symbolic_slot(&target_storage, source_len.clone(), owned);
    let one_past_tail = symbolic_slot(&target_storage, target_len.clone(), owned);
    let mut aliases = RawCellAddressAliases::default();
    let mut table = CollectionSlotStateTable::new();

    table
        .apply_slot_event(
            &types,
            &old_tail,
            CollectionSlotLifecycleEvent::InitializeEmpty { value_ty: owned },
        )
        .expect("old tail slot should initialize before the owner move");
    aliases.add_i32_offset(&source_len, &target_len, 1);
    table
        .transfer_storage_prefix_with_aliases(&source_storage, &target_storage, &aliases)
        .expect("storage transfer should preserve initialized slots");

    assert_eq!(
        table.state_with_aliases(&moved_old_tail, &aliases),
        CollectionSlotState::Initialized(owned),
        "moving a collection owner must not turn an old-len slot into a new-len slot"
    );
    assert_eq!(
        table.state_with_aliases(&one_past_tail, &aliases),
        CollectionSlotState::Uninitialized,
        "new_len denotes the next vacant slot when new_len = old_len + 1"
    );
}

#[test]
fn clearing_an_argument_preserves_only_the_transferred_payload() {
    let (_, ty) = test_types();
    let source = source_storage(ty);
    let output = temporary_storage(9, ty);
    let payload = output.clone().with_projection(
        PlaceProjection::EnumPayload { variant: String::from("Err") }, ty,
    );
    let other = target_storage(ty);
    let mut aliases = RawCellAddressAliases::default();
    aliases.copy_explicit_raw_address_alias(&source, &other);
    aliases.copy_explicit_raw_address_alias(&source, &payload);
    assert!(aliases.raw_address_aliases_for_value(&source).contains(&payload));
    let returned = payload.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(4)), ty,
    );
    let first = source_slot(ty, 4, ty);
    let alias = target_slot(ty, 4, ty);
    let mut slots = CollectionSlotStateTable::new();
    for slot in [&first, &alias, &returned] {
        slots.set_slot_state(slot, CollectionSlotState::Initialized(ty));
    }
    slots.clear_storage_prefix_with_aliases(&source, &aliases, Some(&output));
    assert_eq!(slots.state(&first), CollectionSlotState::Uninitialized);
    assert_eq!(slots.state(&alias), CollectionSlotState::Uninitialized);
    assert_eq!(slots.state(&returned), CollectionSlotState::Initialized(ty));
    assert!(slots.release_storage(&payload).is_err());
}

#[test]
fn owner_projection_survives_two_moves_without_proving_an_address_or_a_live_slot() {
    use super::model::ResourceLocal;
    use super::summary_projection::{SummaryOffset, SummaryPlace, SummaryProjection};

    let (types, ty) = test_types();
    let aliases = RawCellAddressAliases::default();
    let source = source_storage(ty);
    let params = [ResourceLocal {
        name: String::from("source"), ty, mutable: false, place: source.clone(),
    }];
    let original = SummaryPlace { parameter_index: 0, suffix: vec![], ty };
    let wrapper = temporary_storage(5, ty);
    let payload = wrapper.clone().with_projection(
        PlaceProjection::EnumPayload { variant: String::from("Ok") }, ty,
    );
    let target = target_storage(ty);
    let mut slots = CollectionSlotStateTable::new();
    slots.storage_inputs.push((source.clone(), original.clone()));
    slots.transfer_storage_prefix_with_aliases(&source, &payload, &aliases).unwrap();
    slots.transfer_storage_prefix(&payload, &target).unwrap();
    assert!(slots.transferred_storage_input(&params, &types, &aliases, &source).is_none());
    assert!(slots.transferred_storage_input(&params, &types, &aliases, &payload).is_none());
    assert_eq!(slots.transferred_storage_input(&params, &types, &aliases, &target), Some(original));
    assert!(!aliases.raw_address_aliases_for_value(&target).contains(&source));

    let item = target_slot(ty, 4, ty).with_projection(PlaceProjection::Deref, ty);
    let projected = slots.transferred_storage_input(&params, &types, &aliases, &item).unwrap();
    assert_eq!(projected.parameter_index, 0);
    assert_eq!(projected.suffix, vec![
        SummaryProjection::StorageOffset(SummaryOffset::Known(4)),
        SummaryProjection::Deref,
    ]);
    assert_eq!(slots.state(&item), CollectionSlotState::Uninitialized);
    assert!(slots.apply_slot_event(
        &types, &item, CollectionSlotLifecycleEvent::MoveOut { expected_ty: ty },
    ).is_err());
    slots.apply_slot_event(
        &types, &item, CollectionSlotLifecycleEvent::InitializeEmpty { value_ty: ty },
    ).unwrap();
    assert!(slots.release_storage(&target).is_err());
    assert!(slots.transferred_storage_input(&params, &types, &aliases, &target).is_some());
    slots.apply_slot_event(
        &types, &item, CollectionSlotLifecycleEvent::MoveOut { expected_ty: ty },
    ).unwrap();
    slots.release_storage(&target).unwrap();
    assert!(slots.transferred_storage_input(&params, &types, &aliases, &target).is_none());
}

#[test]
fn conditional_storage_provenance_cannot_satisfy_a_traversal_requirement() {
    use super::model::ResourceLocal;
    use super::summary_projection::SummaryPlace;

    let (types, ty) = test_types();
    let aliases = RawCellAddressAliases::default();
    let target = target_storage(ty);
    let params = ["left", "right"].map(|name| ResourceLocal {
        name: String::from(name), ty, mutable: false, place: owner(name, ty),
    });
    let path = |index| {
        let mut slots = CollectionSlotStateTable::new();
        slots.storage_inputs.push((
            target.clone(), SummaryPlace { parameter_index: index, suffix: vec![], ty },
        ));
        slots
    };
    let input = |slots: &CollectionSlotStateTable| {
        slots.transferred_storage_input(&params, &types, &aliases, &target)
    };
    let same = CollectionSlotStateTable::merge_paths(&[path(0), path(0)]);
    assert_eq!(input(&same).unwrap().parameter_index, 0);
    let different = CollectionSlotStateTable::merge_paths(&[path(0), path(1)]);
    assert!(input(&different).is_none());
    let fresh = CollectionSlotStateTable::merge_paths(&[path(0), CollectionSlotStateTable::new()]);
    assert!(input(&fresh).is_none());
    let mut ambiguous = path(0);
    ambiguous.storage_inputs.extend(path(1).storage_inputs);
    assert!(input(&ambiguous).is_none());
    let joined = CollectionSlotStateTable::merge_paths(&[path(0), ambiguous]);
    assert!(input(&joined).is_none());
    let mut cleared = path(0);
    cleared.clear_storage_prefix_with_aliases(&target, &aliases, None);
    assert!(input(&cleared).is_none());

    // match の束縛先は移動元と同じ領域を指す。移動元を除くときに
    // 同じ領域の所有権を得た束縛先の由来まで除かない。
    let payload = temporary_storage(3, ty);
    let mut aliases = RawCellAddressAliases::default();
    aliases.copy_explicit_raw_address_alias(&target, &payload);
    assert!(aliases.raw_address_aliases_for_value(&target).contains(&payload));
    let mut moved = path(0);
    moved.transfer_storage_prefix_with_aliases(&target, &payload, &aliases).unwrap();
    assert_eq!(moved.storage_inputs.len(), 1);
    assert_eq!(moved.storage_inputs[0].0, payload);
}

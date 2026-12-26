use super::*;
use crate::resource::model::{ResourceId, StorageId, StorageOrigin};
use crate::resource::owner_transfer::transfer_owner_state;
use crate::resource::place_utils::replace_place_prefix;
use crate::types::TypeId;
use alloc::string::String;
use alloc::vec::Vec;

fn root(id: usize) -> Place {
    Place::temporary(ResourceId(id), TypeId(1))
}

fn payload(root: &Place) -> Place {
    root.clone().with_projection(
        PlaceProjection::EnumPayload {
            variant: String::from("Err"),
        },
        TypeId(2),
    )
}

fn field(place: &Place, index: usize) -> Place {
    place.clone().with_projection(
        PlaceProjection::Field {
            index,
            offset_bytes: 4 * index,
        },
        TypeId(3),
    )
}

fn run_sequentially(
    owners: &mut OwnerTable,
    aliases: &mut RawCellAddressAliases,
    origins: &mut StorageOriginTable,
    source: &Place,
    target: &Place,
    entries: &[OwnerStateEntry],
) {
    for entry in entries {
        let place = replace_place_prefix(&entry.place, source, target).unwrap();
        match entry.state {
            OwnerState::NoFreeObligation => owners.set_state(&place, OwnerState::NoFreeObligation),
            OwnerState::Live { .. } | OwnerState::MaybeFreed { .. } => transfer_owner_state(
                owners,
                aliases,
                origins,
                &entry.place,
                &entry.place,
                &place,
                entry.state.clone(),
            ),
            _ => panic!("expected available owner"),
        }
    }
}

#[test]
fn independent_fields_match_sequential_transfers() {
    for count in [16, 17, 64, 129] {
        let source = root(1);
        let target = field(&root(2), 3);
        let mut owners = OwnerTable::default();
        let mut aliases = RawCellAddressAliases::default();
        let mut origins = StorageOriginTable::default();
        let views = RawAddressViewTable::default();
        owners.set_state(&payload(&source), OwnerState::NoFreeObligation);
        aliases.mark(&payload(&source));
        aliases.mark(&payload(&target));
        aliases.copy_explicit_raw_address_alias(&root(3), &root(4));
        origins.mark_owned(&root(4));
        origins.mark_origin_source_for_oracle(&root(4), root(3));
        origins.mark_owned(&field(&root(2), 1));
        for i in (0..count).rev() {
            let src = field(&payload(&source), i);
            let dst = field(&payload(&target), i);
            if i % 3 == 0 {
                owners.set_state(
                    &src,
                    OwnerState::MaybeFreed {
                        storage: Some(StorageId(i)),
                    },
                );
            } else {
                owners.allocate(&src);
            }
            owners.set_state(&dst, OwnerState::Moved);
            if i % 2 == 0 {
                aliases.mark(&src);
            }
            aliases.mark(&field(&src, 1));
            aliases.mark(&dst);
            aliases.i32_facts.set_value(&src, i as i32);
            aliases.i32_facts.set_value(&dst, -1);
            aliases.record_raw_address_view_origin(&src, &root(5));
            origins.mark_origin(&dst, StorageOrigin::Internal);
            origins.mark_origin_source_for_oracle(&dst, root(5));
        }
        let entries = owners.descendant_entries(&source);
        let (mut expected_owners, mut expected_aliases, mut expected_origins) =
            (owners.clone(), aliases.clone(), origins.clone());
        run_sequentially(
            &mut expected_owners,
            &mut expected_aliases,
            &mut expected_origins,
            &source,
            &target,
            &entries,
        );
        assert!(transfer_independent_leaves(
            &mut owners,
            &mut aliases,
            &views,
            &mut origins,
            &source,
            &target,
            &entries
        ));
        assert_eq!(owners.oracle_snapshot(), expected_owners.oracle_snapshot());
        assert_eq!(aliases, expected_aliases);
        assert_eq!(
            origins.oracle_snapshot(),
            expected_origins.oracle_snapshot()
        );
    }
}

#[test]
fn coupled_moves_fall_back_without_modifying_state() {
    for mode in 0..12 {
        let source = root(1);
        let mut target = root(2);
        let mut owners = OwnerTable::default();
        let mut aliases = RawCellAddressAliases::default();
        let mut origins = StorageOriginTable::default();
        let mut views = RawAddressViewTable::default();
        let first = field(&source, 0);
        for i in 0..24 {
            let place = field(&source, i);
            owners.allocate(&place);
            aliases.mark(&place);
        }
        match mode {
            0 => target = field(&source, 25),
            1 => aliases.copy_explicit_raw_address_alias(&first, &root(3)),
            2 => views.mark_non_owning(&first),
            3 => owners.allocate(&field(&first, 2)),
            4 => owners.set_state(&first, OwnerState::Moved),
            5 => owners.set_state(&first, OwnerState::Freed),
            6 => owners.set_state(&first, OwnerState::Reserved { storage: None }),
            7 => aliases.mark(&first.with_projection(PlaceProjection::Deref, TypeId(1))),
            8 => origins.mark_owned(&source),
            9 => target = Place::unknown(TypeId(1)),
            10 => origins.mark_owned(&field(&first, 3)),
            11 => target = target.with_projection(PlaceProjection::Deref, TypeId(1)),
            _ => unreachable!(),
        }
        let entries = owners.descendant_entries(&source);
        let before = (
            owners.oracle_snapshot(),
            aliases.clone(),
            origins.oracle_snapshot(),
        );
        assert!(
            !transfer_independent_leaves(
                &mut owners,
                &mut aliases,
                &views,
                &mut origins,
                &source,
                &target,
                &entries
            ),
            "mode {mode}"
        );
        assert_eq!(
            (owners.oracle_snapshot(), aliases, origins.oracle_snapshot()),
            before
        );
    }
}

#[test]
fn only_aliases_with_the_requested_root_add_descendants() {
    use crate::resource::owner_alias::aliased_owner_descendant_entries;
    let src = root(1);
    let other = root(2);
    let mut owners = OwnerTable::default();
    let mut aliases = RawCellAddressAliases::default();
    aliases.copy_explicit_raw_address_alias(&root(3), &root(4));
    let leaf = other
        .clone()
        .with_projection(PlaceProjection::Deref, TypeId(1));
    owners.allocate(&leaf);
    assert!(aliased_owner_descendant_entries(&owners, &aliases, &src).is_empty());
    aliases.copy_explicit_raw_address_alias(&src, &other);
    let entries = aliased_owner_descendant_entries(&owners, &aliases, &src);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].entry.place, leaf);
    assert_eq!(entries[0].suffix, Vec::from([PlaceProjection::Deref]));
}

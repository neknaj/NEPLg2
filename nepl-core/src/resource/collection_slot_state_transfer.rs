use alloc::boxed::Box;
use alloc::vec::Vec;

use super::collection_slot_lifecycle::{
    CollectionSlotLifecycleOp, CollectionSlotLifecycleRefutation, CollectionSlotState,
};
use super::collection_slot_state_identity::place_covers_slot;
use super::collection_slot_state_merge::merge_collection_slot_states;
use super::collection_slot_state_table::{
    CollectionSlotInitializedRangeStateEntry, CollectionSlotStateEntry, CollectionSlotStateTable,
    CollectionSlotTableRefutation,
};
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, PlaceProjection, ResourceOffset};
use super::place_utils::{
    push_unique_place, replace_embedded_place_prefixes, replace_place_prefix, should_track,
};
use super::raw_cell_value_flow_alias::place_with_canonical_symbolic_offsets;

impl CollectionSlotStateTable {
    pub(super) fn transfer_storage_prefix(
        &mut self,
        source: &Place,
        target: &Place,
    ) -> Result<(), CollectionSlotTableRefutation> {
        if source == target {
            return Ok(());
        }
        if !should_track(source) {
            return Ok(());
        }
        if !should_track(target) {
            self.clear_storage_prefix(source);
            return Ok(());
        }
        self.require_transfer_target_vacant(source, target)?;

        let moved_entries = Self::entries_under_prefix(&self.slots, source, target)?;
        let requirements = Self::entries_under_prefix(&self.input_requirements, source, target)?;
        let moved_ranges = self.initialized_ranges_under_prefix(source, target)?;
        let moved_maybe_ranges = self.maybe_initialized_ranges_under_prefix(source, target)?;
        let released_storage = transfer_storage_markers(&self.released_storage, source, target);
        let maybe_released_storage =
            transfer_storage_markers(&self.maybe_released_storage, source, target);
        let inputs = self.transferred_storage_inputs(core::slice::from_ref(source), target);
        self.clear_storage_prefix(source);
        self.storage_inputs = inputs;
        self.input_requirements.extend(requirements);
        for entry in moved_entries {
            self.set_slot_state(&entry.slot, entry.state);
        }
        self.initialized_ranges.extend(moved_ranges);
        self.maybe_initialized_ranges.extend(moved_maybe_ranges);
        self.weaken_slots_described_by_maybe_ranges_with_aliases(&RawCellAddressAliases::default());
        self.released_storage = released_storage;
        self.maybe_released_storage = maybe_released_storage;
        Ok(())
    }

    pub(super) fn transfer_storage_prefix_with_aliases(
        &mut self,
        source: &Place,
        target: &Place,
        raw_aliases: &RawCellAddressAliases,
    ) -> Result<(), CollectionSlotTableRefutation> {
        if source == target {
            return Ok(());
        }
        if !should_track(source) {
            return Ok(());
        }
        let source_candidates = storage_transfer_alias_candidates(source, raw_aliases);
        if !should_track(target) {
            self.clear_storage_prefixes(&source_candidates);
            return Ok(());
        }
        self.require_transfer_target_vacant_with_sources(&source_candidates, target)?;

        let moved_entries = Self::entries_under_alias_prefixes(
            &self.slots,
            &source_candidates,
            target,
            raw_aliases,
        )?;
        let requirements = Self::entries_under_alias_prefixes(
            &self.input_requirements,
            &source_candidates,
            target,
            raw_aliases,
        )?;
        let moved_ranges =
            self.initialized_ranges_under_alias_prefixes(&source_candidates, target, raw_aliases)?;
        let moved_maybe_ranges = self.maybe_initialized_ranges_under_alias_prefixes(
            &source_candidates,
            target,
            raw_aliases,
        )?;
        let released_storage = transfer_storage_markers_with_aliases(
            &self.released_storage,
            &source_candidates,
            target,
            raw_aliases,
        );
        let maybe_released_storage = transfer_storage_markers_with_aliases(
            &self.maybe_released_storage,
            &source_candidates,
            target,
            raw_aliases,
        );
        let inputs = self.transferred_storage_inputs(&source_candidates, target);
        self.clear_storage_prefixes(&source_candidates);
        self.storage_inputs = inputs;
        self.input_requirements.extend(requirements);
        for entry in moved_entries {
            self.set_slot_state(&entry.slot, entry.state);
        }
        self.initialized_ranges.extend(moved_ranges);
        self.maybe_initialized_ranges.extend(moved_maybe_ranges);
        self.weaken_slots_described_by_maybe_ranges_with_aliases(raw_aliases);
        self.released_storage = released_storage;
        self.maybe_released_storage = maybe_released_storage;
        Ok(())
    }

    /// 移動先が移動元の別名に含まれる場合も、移動先の由来は残す。
    /// 異なる仮引数が同じ領域に対応する場合は、後の照合でどちらも採用しない。
    fn transferred_storage_inputs(
        &mut self,
        sources: &[Place],
        target: &Place,
    ) -> Vec<(Place, super::summary_projection::SummaryPlace)> {
        let mut inputs = core::mem::take(&mut self.storage_inputs);
        inputs.retain_mut(|(place, _)| {
            if let Some(moved) = sources.iter().find_map(|source| {
                replace_place_prefix(place, source, target)
            }) {
                *place = moved;
                true
            } else {
                !place_covers_slot(place, target)
            }
        });
        inputs
    }

    pub(super) fn clear_storage_prefix(&mut self, storage: &Place) {
        self.storage_inputs.retain(|(place, _)| !place_covers_slot(place, storage));
        self.input_requirements
            .retain(|entry| !place_covers_slot(&entry.slot, storage));
        self.slots
            .retain(|entry| !place_covers_slot(&entry.slot, storage));
        self.initialized_ranges
            .retain(|entry| !place_covers_slot(&entry.storage, storage));
        self.maybe_initialized_ranges
            .retain(|entry| !place_covers_slot(&entry.storage, storage));
        self.released_storage
            .retain(|released| !place_covers_slot(released, storage));
        self.maybe_released_storage
            .retain(|released| !place_covers_slot(released, storage));
    }

    pub(super) fn clear_storage_prefix_with_aliases(
        &mut self,
        storage: &Place,
        raw_aliases: &RawCellAddressAliases,
    ) {
        let storage_candidates = storage_transfer_alias_candidates(storage, raw_aliases);
        self.clear_storage_prefixes(&storage_candidates);
    }

    fn clear_storage_prefixes(&mut self, storages: &[Place]) {
        self.storage_inputs.retain(|(place, _)| {
            !storages.iter().any(|storage| place_covers_slot(place, storage))
        });
        self.input_requirements.retain(|entry| {
            !storages
                .iter()
                .any(|storage| place_covers_slot(&entry.slot, storage))
        });
        self.slots.retain(|entry| {
            !storages
                .iter()
                .any(|storage| place_covers_slot(&entry.slot, storage))
        });
        self.initialized_ranges.retain(|entry| {
            !storages
                .iter()
                .any(|storage| place_covers_slot(&entry.storage, storage))
        });
        self.maybe_initialized_ranges.retain(|entry| {
            !storages
                .iter()
                .any(|storage| place_covers_slot(&entry.storage, storage))
        });
        self.released_storage.retain(|released| {
            !storages
                .iter()
                .any(|storage| place_covers_slot(released, storage))
        });
        self.maybe_released_storage.retain(|released| {
            !storages
                .iter()
                .any(|storage| place_covers_slot(released, storage))
        });
    }

    fn require_transfer_target_vacant(
        &self,
        source: &Place,
        target: &Place,
    ) -> Result<(), CollectionSlotTableRefutation> {
        for entry in self.slots.iter().filter(|entry| {
            place_covers_slot(&entry.slot, target) && !place_covers_slot(&entry.slot, source)
        }) {
            return Err(value_transfer_refutation(&entry.slot, entry.state));
        }
        for entry in self.initialized_ranges.iter().filter(|entry| {
            place_covers_slot(&entry.storage, target) && !place_covers_slot(&entry.storage, source)
        }) {
            return Err(value_transfer_refutation(
                &entry.storage,
                CollectionSlotState::Initialized(entry.value_ty),
            ));
        }
        for entry in self.maybe_initialized_ranges.iter().filter(|entry| {
            place_covers_slot(&entry.storage, target) && !place_covers_slot(&entry.storage, source)
        }) {
            return Err(value_transfer_refutation(
                &entry.storage,
                CollectionSlotState::MaybeInitialized(Some(entry.value_ty)),
            ));
        }
        if let Some(released) = self
            .released_storage
            .iter()
            .find(|released| place_covers_slot(released, target))
        {
            return Err(value_transfer_refutation(
                released,
                CollectionSlotState::Released,
            ));
        }
        if let Some(released) = self
            .maybe_released_storage
            .iter()
            .find(|released| place_covers_slot(released, target))
        {
            return Err(value_transfer_refutation(
                released,
                CollectionSlotState::MaybeReleased,
            ));
        }
        Ok(())
    }

    fn require_transfer_target_vacant_with_sources(
        &self,
        sources: &[Place],
        target: &Place,
    ) -> Result<(), CollectionSlotTableRefutation> {
        for entry in self.slots.iter().filter(|entry| {
            place_covers_slot(&entry.slot, target)
                && !sources
                    .iter()
                    .any(|source| place_covers_slot(&entry.slot, source))
        }) {
            return Err(value_transfer_refutation(&entry.slot, entry.state));
        }
        for entry in self.initialized_ranges.iter().filter(|entry| {
            place_covers_slot(&entry.storage, target)
                && !sources
                    .iter()
                    .any(|source| place_covers_slot(&entry.storage, source))
        }) {
            return Err(value_transfer_refutation(
                &entry.storage,
                CollectionSlotState::Initialized(entry.value_ty),
            ));
        }
        for entry in self.maybe_initialized_ranges.iter().filter(|entry| {
            place_covers_slot(&entry.storage, target)
                && !sources
                    .iter()
                    .any(|source| place_covers_slot(&entry.storage, source))
        }) {
            return Err(value_transfer_refutation(
                &entry.storage,
                CollectionSlotState::MaybeInitialized(Some(entry.value_ty)),
            ));
        }
        if let Some(released) = self
            .released_storage
            .iter()
            .find(|released| place_covers_slot(released, target))
        {
            return Err(value_transfer_refutation(
                released,
                CollectionSlotState::Released,
            ));
        }
        if let Some(released) = self
            .maybe_released_storage
            .iter()
            .find(|released| place_covers_slot(released, target))
        {
            return Err(value_transfer_refutation(
                released,
                CollectionSlotState::MaybeReleased,
            ));
        }
        Ok(())
    }

    fn entries_under_prefix(
        source_entries: &[CollectionSlotStateEntry],
        source: &Place,
        target: &Place,
    ) -> Result<Vec<CollectionSlotStateEntry>, CollectionSlotTableRefutation> {
        let mut entries: Vec<CollectionSlotStateEntry> = Vec::new();
        for entry in source_entries
            .iter()
            .filter(|entry| place_covers_slot(&entry.slot, source))
        {
            let Some(slot) = replace_storage_transfer_place(&entry.slot, source, target) else {
                return Err(value_transfer_refutation(
                    &entry.slot,
                    CollectionSlotState::Uninitialized,
                ));
            };
            entries.push(CollectionSlotStateEntry {
                slot,
                state: entry.state,
            });
        }
        Ok(entries)
    }

    fn entries_under_alias_prefixes(
        source_entries: &[CollectionSlotStateEntry],
        sources: &[Place],
        target: &Place,
        raw_aliases: &RawCellAddressAliases,
    ) -> Result<Vec<CollectionSlotStateEntry>, CollectionSlotTableRefutation> {
        let mut entries: Vec<CollectionSlotStateEntry> = Vec::new();
        for entry in source_entries {
            let Some(source) = sources
                .iter()
                .find(|source| place_covers_slot(&entry.slot, source))
            else {
                continue;
            };
            let Some(slot) = replace_storage_transfer_place_with_aliases(
                &entry.slot,
                source,
                target,
                raw_aliases,
            ) else {
                return Err(value_transfer_refutation(
                    &entry.slot,
                    CollectionSlotState::Uninitialized,
                ));
            };
            if let Some(existing) = entries.iter_mut().find(|existing| existing.slot == slot) {
                existing.state = merge_collection_slot_states(existing.state, entry.state);
            } else {
                entries.push(CollectionSlotStateEntry {
                    slot,
                    state: entry.state,
                });
            }
        }
        Ok(entries)
    }

    fn initialized_ranges_under_prefix(
        &self,
        source: &Place,
        target: &Place,
    ) -> Result<Vec<CollectionSlotInitializedRangeStateEntry>, CollectionSlotTableRefutation> {
        self.ranges_under_prefix(&self.initialized_ranges, source, target)
    }

    fn maybe_initialized_ranges_under_prefix(
        &self,
        source: &Place,
        target: &Place,
    ) -> Result<Vec<CollectionSlotInitializedRangeStateEntry>, CollectionSlotTableRefutation> {
        self.ranges_under_prefix(&self.maybe_initialized_ranges, source, target)
    }

    fn ranges_under_prefix(
        &self,
        source_ranges: &[CollectionSlotInitializedRangeStateEntry],
        source: &Place,
        target: &Place,
    ) -> Result<Vec<CollectionSlotInitializedRangeStateEntry>, CollectionSlotTableRefutation> {
        let mut ranges = Vec::new();
        for entry in source_ranges
            .iter()
            .filter(|entry| place_covers_slot(&entry.storage, source))
        {
            let Some(storage) = replace_storage_transfer_place(&entry.storage, source, target)
            else {
                return Err(value_transfer_refutation(
                    &entry.storage,
                    CollectionSlotState::Uninitialized,
                ));
            };
            let initialized_counts = entry
                .initialized_counts
                .iter()
                .map(|count| {
                    replace_related_storage_transfer_place(count, source, target)
                        .unwrap_or_else(|| count.clone())
                })
                .collect();
            ranges.push(CollectionSlotInitializedRangeStateEntry {
                storage,
                initialized_counts,
                value_ty: entry.value_ty,
                element_stride: entry.element_stride,
            });
        }
        Ok(ranges)
    }

    fn initialized_ranges_under_alias_prefixes(
        &self,
        sources: &[Place],
        target: &Place,
        raw_aliases: &RawCellAddressAliases,
    ) -> Result<Vec<CollectionSlotInitializedRangeStateEntry>, CollectionSlotTableRefutation> {
        self.ranges_under_alias_prefixes(&self.initialized_ranges, sources, target, raw_aliases)
    }

    fn maybe_initialized_ranges_under_alias_prefixes(
        &self,
        sources: &[Place],
        target: &Place,
        raw_aliases: &RawCellAddressAliases,
    ) -> Result<Vec<CollectionSlotInitializedRangeStateEntry>, CollectionSlotTableRefutation> {
        self.ranges_under_alias_prefixes(
            &self.maybe_initialized_ranges,
            sources,
            target,
            raw_aliases,
        )
    }

    fn ranges_under_alias_prefixes(
        &self,
        source_ranges: &[CollectionSlotInitializedRangeStateEntry],
        sources: &[Place],
        target: &Place,
        raw_aliases: &RawCellAddressAliases,
    ) -> Result<Vec<CollectionSlotInitializedRangeStateEntry>, CollectionSlotTableRefutation> {
        let mut ranges = Vec::new();
        for entry in source_ranges {
            let Some(source) = sources
                .iter()
                .find(|source| place_covers_slot(&entry.storage, source))
            else {
                continue;
            };
            let Some(storage) = replace_storage_transfer_place_with_aliases(
                &entry.storage,
                source,
                target,
                raw_aliases,
            ) else {
                return Err(value_transfer_refutation(
                    &entry.storage,
                    CollectionSlotState::Uninitialized,
                ));
            };
            let initialized_counts = entry
                .initialized_counts
                .iter()
                .map(|count| {
                    replace_related_storage_transfer_place_with_aliases(
                        count,
                        source,
                        target,
                        raw_aliases,
                    )
                    .unwrap_or_else(|| count.clone())
                })
                .collect();
            ranges.push(CollectionSlotInitializedRangeStateEntry {
                storage,
                initialized_counts,
                value_ty: entry.value_ty,
                element_stride: entry.element_stride,
            });
        }
        Ok(ranges)
    }
}

fn transfer_storage_markers(markers: &[Place], source: &Place, target: &Place) -> Vec<Place> {
    let mut out = Vec::new();
    for marker in markers {
        let moved = replace_storage_transfer_place(marker, source, target)
            .unwrap_or_else(|| marker.clone());
        push_unique_place(&mut out, &moved);
    }
    out
}

fn transfer_storage_markers_with_aliases(
    markers: &[Place],
    sources: &[Place],
    target: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> Vec<Place> {
    let mut out = Vec::new();
    for marker in markers {
        let moved = sources
            .iter()
            .find_map(|source| {
                replace_storage_transfer_place_with_aliases(marker, source, target, raw_aliases)
            })
            .unwrap_or_else(|| marker.clone());
        push_unique_place(&mut out, &moved);
    }
    out
}

fn replace_storage_transfer_place(place: &Place, source: &Place, target: &Place) -> Option<Place> {
    let moved = replace_place_prefix(place, source, target)?;
    let Some((owner_source, owner_target)) = storage_transfer_owner_prefixes(source, target) else {
        return Some(moved);
    };
    Some(replace_embedded_place_prefixes(
        &moved,
        &owner_source,
        &owner_target,
    ))
}

fn replace_storage_transfer_place_with_aliases(
    place: &Place,
    source: &Place,
    target: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> Option<Place> {
    let moved = replace_place_prefix(place, source, target)?;
    let moved = if let Some((owner_source, owner_target)) =
        storage_transfer_owner_prefixes(source, target)
    {
        replace_embedded_storage_transfer_prefixes(
            &moved,
            &owner_source,
            &owner_target,
            raw_aliases,
        )
    } else {
        moved
    };
    Some(place_with_canonical_symbolic_offsets(&moved, raw_aliases))
}

fn replace_related_storage_transfer_place(
    place: &Place,
    source: &Place,
    target: &Place,
) -> Option<Place> {
    if let Some(moved) = replace_storage_transfer_place(place, source, target) {
        return Some(moved);
    }
    let Some((owner_source, owner_target)) = storage_transfer_owner_prefixes(source, target) else {
        return None;
    };
    let moved = replace_place_prefix(place, &owner_source, &owner_target)?;
    Some(replace_embedded_place_prefixes(
        &moved,
        &owner_source,
        &owner_target,
    ))
}

fn replace_related_storage_transfer_place_with_aliases(
    place: &Place,
    source: &Place,
    target: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> Option<Place> {
    if let Some(moved) =
        replace_storage_transfer_place_with_aliases(place, source, target, raw_aliases)
    {
        return Some(moved);
    }
    let Some((owner_source, owner_target)) = storage_transfer_owner_prefixes(source, target) else {
        return None;
    };
    let moved = replace_place_prefix(place, &owner_source, &owner_target)?;
    let moved = replace_embedded_storage_transfer_prefixes(
        &moved,
        &owner_source,
        &owner_target,
        raw_aliases,
    );
    Some(place_with_canonical_symbolic_offsets(&moved, raw_aliases))
}

fn replace_embedded_storage_transfer_prefixes(
    place: &Place,
    source: &Place,
    target: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> Place {
    let mut out = place.clone();
    out.projections = out
        .projections
        .iter()
        .map(|projection| {
            replace_storage_transfer_projection_places(projection, source, target, raw_aliases)
        })
        .collect();
    out
}

fn replace_storage_transfer_projection_places(
    projection: &PlaceProjection,
    source: &Place,
    target: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> PlaceProjection {
    match projection {
        PlaceProjection::Field {
            index,
            offset_bytes,
        } => PlaceProjection::Field {
            index: *index,
            offset_bytes: *offset_bytes,
        },
        PlaceProjection::TupleField {
            index,
            offset_bytes,
        } => PlaceProjection::TupleField {
            index: *index,
            offset_bytes: *offset_bytes,
        },
        PlaceProjection::EnumPayload { variant } => PlaceProjection::EnumPayload {
            variant: variant.clone(),
        },
        PlaceProjection::Deref => PlaceProjection::Deref,
        PlaceProjection::StorageOffset(offset) => PlaceProjection::StorageOffset(
            replace_storage_transfer_offset_places(offset, source, target, raw_aliases),
        ),
    }
}

fn replace_storage_transfer_offset_places(
    offset: &ResourceOffset,
    source: &Place,
    target: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> ResourceOffset {
    match offset {
        ResourceOffset::Known(value) => ResourceOffset::Known(*value),
        ResourceOffset::Symbolic { place } => {
            replace_storage_transfer_offset_place(place, 1, 0, source, target, raw_aliases)
        }
        ResourceOffset::ScaledSymbolic { place, scale } => {
            replace_storage_transfer_offset_place(place, *scale, 0, source, target, raw_aliases)
        }
        ResourceOffset::Offset { place, offset } => {
            replace_storage_transfer_offset_place(place, 1, *offset, source, target, raw_aliases)
        }
        ResourceOffset::ScaledOffset {
            place,
            offset,
            scale,
        } => replace_storage_transfer_offset_place(
            place,
            *scale,
            *offset,
            source,
            target,
            raw_aliases,
        ),
        ResourceOffset::Unknown => ResourceOffset::Unknown,
    }
}

fn replace_storage_transfer_offset_place(
    place: &Place,
    scale: usize,
    offset: i64,
    source: &Place,
    target: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> ResourceOffset {
    let Some(replaced) = replace_place_prefix(place, source, target) else {
        return resource_offset_from_symbolic_shift(place.clone(), scale, offset);
    };
    if scalar_places_equivalent(place, &replaced, raw_aliases) {
        return resource_offset_from_symbolic_shift(replaced, scale, offset);
    }
    if let Some(offset) = storage_transfer_offset_shift(place, &replaced, offset, raw_aliases) {
        return resource_offset_from_symbolic_shift(replaced, scale, offset);
    }
    resource_offset_from_symbolic_shift(place.clone(), scale, offset)
}

fn storage_transfer_offset_shift(
    source_place: &Place,
    target_place: &Place,
    existing_offset: i64,
    raw_aliases: &RawCellAddressAliases,
) -> Option<i64> {
    let mut shift = None;
    for (candidate, offset) in raw_aliases.i32_offset_targets(source_place) {
        if !scalar_places_equivalent(&candidate, target_place, raw_aliases) {
            continue;
        }
        let shifted = existing_offset.checked_sub(offset)?;
        match shift {
            Some(existing) if existing != shifted => return None,
            Some(_) => {}
            None => shift = Some(shifted),
        }
    }
    shift
}

fn scalar_places_equivalent(
    left: &Place,
    right: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> bool {
    left == right
        || raw_aliases
            .scalar_aliases_for_value(left)
            .iter()
            .any(|alias| alias == right)
        || raw_aliases
            .scalar_aliases_for_value(right)
            .iter()
            .any(|alias| alias == left)
}

fn resource_offset_from_symbolic_shift(place: Place, scale: usize, offset: i64) -> ResourceOffset {
    match (scale, offset) {
        (1, 0) => ResourceOffset::Symbolic {
            place: Box::new(place),
        },
        (_, 0) => ResourceOffset::ScaledSymbolic {
            place: Box::new(place),
            scale,
        },
        (1, _) => ResourceOffset::Offset {
            place: Box::new(place),
            offset,
        },
        _ => ResourceOffset::ScaledOffset {
            place: Box::new(place),
            offset,
            scale,
        },
    }
}

fn storage_transfer_owner_prefixes(source: &Place, target: &Place) -> Option<(Place, Place)> {
    let common_suffix_len = common_projection_suffix_len(&source.projections, &target.projections);
    if common_suffix_len == 0 || common_suffix_len > source.projections.len() {
        return None;
    }
    let mut owner_source = source.clone();
    owner_source
        .projections
        .truncate(source.projections.len() - common_suffix_len);
    let mut owner_target = target.clone();
    owner_target
        .projections
        .truncate(target.projections.len() - common_suffix_len);
    if owner_source == *source || owner_source == owner_target {
        return None;
    }
    Some((owner_source, owner_target))
}

fn common_projection_suffix_len(
    left: &[super::model::PlaceProjection],
    right: &[super::model::PlaceProjection],
) -> usize {
    left.iter()
        .rev()
        .zip(right.iter().rev())
        .take_while(|(left, right)| left == right)
        .count()
}

fn storage_transfer_alias_candidates(
    source: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> Vec<Place> {
    let mut candidates = Vec::new();
    push_unique_place(&mut candidates, source);
    for alias in raw_aliases.raw_address_aliases_for_value(source) {
        push_unique_place(&mut candidates, &alias);
    }
    for alias in raw_aliases.prefix_aliases_for(source) {
        push_unique_place(&mut candidates, &alias);
    }
    let canonical_owner = raw_aliases.canonicalize_owner_cell_address(source);
    push_unique_place(&mut candidates, &canonical_owner);
    let canonical_offset = place_with_canonical_symbolic_offsets(source, raw_aliases);
    push_unique_place(&mut candidates, &canonical_offset);
    let canonical_owner_offset =
        place_with_canonical_symbolic_offsets(&canonical_owner, raw_aliases);
    push_unique_place(&mut candidates, &canonical_owner_offset);
    candidates
}

fn value_transfer_refutation(
    slot: &Place,
    state: CollectionSlotState,
) -> CollectionSlotTableRefutation {
    CollectionSlotTableRefutation {
        slot: slot.clone(),
        reason: CollectionSlotLifecycleRefutation::Unavailable {
            operation: CollectionSlotLifecycleOp::ValueTransfer,
            state,
        },
    }
}

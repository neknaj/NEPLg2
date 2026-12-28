use alloc::collections::BTreeSet;
use alloc::vec::Vec;

use super::collection_slot_lifecycle::CollectionSlotState;
use super::collection_slot_state_identity::place_covers_slot;
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, PlaceProjection, ResourceOffset};
use super::place_utils::push_unique_place;
use super::raw_cell_value_flow_alias::place_with_canonical_symbolic_offsets;
use super::summary_projection::{
    resource_offset_from_shifted_scaled_i32, resource_offset_from_symbolic_shift,
};
use crate::types::TypeId;

/// 各経路で同じ変数が指す要素を、定数または元の添字との差分で表す。
fn resolve_slot_index(slot: &Place, aliases: &RawCellAddressAliases) -> Place {
    let mut out = place_with_canonical_symbolic_offsets(slot, aliases);
    for (source, target) in slot.projections.iter().zip(&mut out.projections) {
        let (place, scale) = match source {
            PlaceProjection::StorageOffset(ResourceOffset::ScaledSymbolic { place, scale }) => {
                (place, *scale)
            }
            PlaceProjection::StorageOffset(ResourceOffset::Symbolic { place }) => (place, 1),
            _ => continue,
        };
        if let Some(known) = aliases
            .i32_value(place)
            .and_then(|v| resource_offset_from_shifted_scaled_i32(v, 0, scale))
        {
            *target = PlaceProjection::StorageOffset(known);
        }
    }
    out
}

/// 削除後の追加先が、ある経路では 0、別の経路では元の長さ - 1 に等しい場合がある。
/// 差分の等式から変数を列挙し、全経路で対応する要素を特定できた候補だけを使う。
fn common_slot_indices(
    paths: &[&CollectionSlotStateTable],
    aliases: &[&RawCellAddressAliases],
) -> BTreeSet<Place> {
    let mut candidates = BTreeSet::new();
    for (path, aliases) in paths.iter().zip(aliases) {
        for entry in path.entries() {
            for (i, projection) in entry.slot.projections.iter().enumerate() {
                let (source, offset, scale) = match projection {
                    PlaceProjection::StorageOffset(ResourceOffset::ScaledOffset {
                        place,
                        offset,
                        scale,
                    }) => (place, offset, *scale),
                    PlaceProjection::StorageOffset(ResourceOffset::Offset { place, offset }) => {
                        (place, offset, 1)
                    }
                    _ => continue,
                };
                for (target, displacement) in aliases.i32_offset_targets(source) {
                    if displacement == *offset {
                        let mut candidate = entry.slot.clone();
                        candidate.projections[i] = PlaceProjection::StorageOffset(
                            resource_offset_from_symbolic_shift(target, scale, 0),
                        );
                        candidates.insert(candidate);
                    }
                }
            }
        }
    }
    candidates.retain(|candidate| {
        paths.iter().zip(aliases).all(|(path, aliases)| {
            let resolved = resolve_slot_index(candidate, aliases);
            path.entries().iter().any(|e| e.slot == resolved)
        })
    });
    candidates
}

impl CollectionSlotStateTable {
    pub fn merge_paths(paths: &[CollectionSlotStateTable]) -> Self {
        let path_refs = paths.iter().collect::<Vec<_>>();
        Self::merge_path_refs(&path_refs)
    }

    /// 分岐前の長さと分岐後の長さの差は、挿入や末尾の削除の成否に依存する。
    /// 各経路で等価性を確認できた添字だけを同じ表現にそろえてから初期化状態を合流させる。
    pub(super) fn merge_paths_with_offsets(
        paths: &[&Self],
        aliases: &[&RawCellAddressAliases],
    ) -> Self {
        use alloc::borrow::Cow;
        debug_assert_eq!(paths.len(), aliases.len());
        let shifted = |entry: &super::collection_slot_state_table::CollectionSlotStateEntry| {
            entry.slot.projections.iter().any(|p| {
                matches!(
                    p,
                    PlaceProjection::StorageOffset(
                        ResourceOffset::ScaledOffset { .. } | ResourceOffset::Offset { .. }
                    )
                )
            })
        };
        if paths.len() < 2 || !paths.iter().flat_map(|p| p.entries()).any(shifted) {
            return Self::merge_path_refs(paths);
        }
        let mut candidates = BTreeSet::new();
        for entry in paths
            .iter()
            .flat_map(|path| path.entries())
            .filter(|e| !shifted(e))
        {
            if entry.slot.projections.iter().any(|p| {
                matches!(
                    p,
                    PlaceProjection::StorageOffset(
                        ResourceOffset::Symbolic { .. } | ResourceOffset::ScaledSymbolic { .. }
                    )
                )
            }) {
                candidates.insert(&entry.slot);
            }
        }
        let common = common_slot_indices(paths, aliases);
        if candidates.is_empty() && common.is_empty() {
            return Self::merge_path_refs(paths);
        }
        let mut aligned = Vec::with_capacity(paths.len());
        for (path, aliases) in paths.iter().zip(aliases) {
            let mut table = Cow::Borrowed(*path);
            if !common.is_empty() || path.entries().iter().any(shifted) {
                let mut resolved = alloc::collections::BTreeMap::new();
                for candidate in &common {
                    let canonical = resolve_slot_index(candidate, aliases);
                    resolved.entry(canonical).or_insert(candidate);
                }
                for &candidate in &candidates {
                    let canonical = place_with_canonical_symbolic_offsets(candidate, aliases);
                    if canonical != *candidate {
                        resolved.entry(canonical).or_insert(candidate);
                    }
                }
                for (index, entry) in path
                    .entries()
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| !common.is_empty() || shifted(e))
                {
                    let Some(&candidate) = resolved.get(&entry.slot) else {
                        continue;
                    };
                    if !shifted(entry) && !common.contains(candidate) {
                        continue;
                    }
                    if table.entries().iter().any(|other| {
                        super::collection_slot_state_identity::same_collection_slot_identity(
                            &other.slot,
                            candidate,
                        )
                    }) {
                        continue;
                    }
                    table.to_mut().slots[index].slot = candidate.clone();
                }
            }
            aligned.push(table);
        }
        let refs = aligned
            .iter()
            .map(|table| table.as_ref())
            .collect::<Vec<_>>();
        Self::merge_path_refs(&refs)
    }

    pub(super) fn merge_path_refs(paths: &[&CollectionSlotStateTable]) -> Self {
        let mut out = Self::new();
        merge_released_storage(paths, &mut out);
        merge_initialized_ranges(paths, &mut out);
        if let Some((first, rest)) = paths.split_first() {
            out.storage_inputs.extend(
                first.storage_inputs.iter().filter(|entry| {
                    paths.iter().all(|path| {
                        path.storage_inputs.contains(entry)
                            && !path.storage_inputs.iter().any(|(storage, origin)| {
                                storage == &entry.0 && origin != &entry.1
                            })
                    })
                }).cloned(),
            );
            out.input_requirements.extend(
                first
                    .input_requirements
                    .iter()
                    .filter(|entry| {
                        rest.iter()
                            .all(|path| path.input_requirements.contains(entry))
                    })
                    .cloned(),
            );
        }

        let mut slots = Vec::new();
        for path in paths {
            for entry in &path.slots {
                push_unique_place(&mut slots, &entry.slot);
            }
        }

        for slot in slots {
            let mut states = paths
                .iter()
                .map(|path| state_with_initialized_ranges_for_merge(path, &slot));
            if let Some(mut merged) = states.next() {
                for state in states {
                    merged = merge_collection_slot_states(merged, state);
                }
                out.set_slot_state(&slot, merged);
            }
        }

        out.weaken_slots_described_by_maybe_ranges_with_aliases(&RawCellAddressAliases::default());
        out
    }
}

fn merge_initialized_ranges(
    paths: &[&CollectionSlotStateTable],
    out: &mut CollectionSlotStateTable,
) {
    let Some((first, rest)) = paths.split_first() else {
        return;
    };
    out.initialized_ranges.extend(
        first
            .initialized_ranges
            .iter()
            .filter(|entry| {
                rest.iter()
                    .all(|path| path.initialized_ranges.contains(entry))
            })
            .cloned(),
    );
    let mut ranges = Vec::new();
    for path in paths {
        for entry in &path.initialized_ranges {
            push_unique_range(&mut ranges, entry);
        }
        for entry in &path.maybe_initialized_ranges {
            push_unique_range(&mut ranges, entry);
        }
    }
    out.maybe_initialized_ranges.extend(
        ranges
            .into_iter()
            .filter(|entry| !out.initialized_ranges.contains(entry)),
    );
}

fn merge_released_storage(paths: &[&CollectionSlotStateTable], out: &mut CollectionSlotStateTable) {
    let mut storages = Vec::new();
    for path in paths {
        for storage in &path.released_storage {
            push_unique_place(&mut storages, storage);
        }
        for storage in &path.maybe_released_storage {
            push_unique_place(&mut storages, storage);
        }
    }

    for storage in storages {
        let mut saw_release = false;
        let mut all_definitely_released = !paths.is_empty();
        for path in paths {
            let definitely_released = path
                .released_storage
                .iter()
                .any(|released| place_covers_slot(&storage, released));
            let maybe_released = path
                .maybe_released_storage
                .iter()
                .any(|released| place_covers_slot(&storage, released));

            saw_release |= definitely_released || maybe_released;
            all_definitely_released &= definitely_released;
        }

        if all_definitely_released {
            push_unique_place(&mut out.released_storage, &storage);
        } else if saw_release {
            push_unique_place(&mut out.maybe_released_storage, &storage);
        }
    }
}

fn state_with_initialized_ranges_for_merge(
    path: &CollectionSlotStateTable,
    slot: &super::model::Place,
) -> CollectionSlotState {
    let state = path.state(slot);
    let range_state = initialized_range_state_for_merge(path, slot);
    match (state, range_state) {
        (CollectionSlotState::Uninitialized, Some(range_state)) => return range_state,
        (CollectionSlotState::Initialized(actual), Some(range_state)) => {
            // range で支えられている個別 slot の確定性は、その range count を
            // 正にする path-local な i32 fact に依存する。合流後はその条件が
            // 弱まるため、個別 slot も range と同じ maybe state として扱う。
            return merge_range_initialized_state(actual, range_state);
        }
        (CollectionSlotState::MaybeInitialized(slot_ty), Some(range_state)) => {
            return merge_range_maybe_initialized_state(slot_ty, range_state);
        }
        (state, _) if !matches!(state, CollectionSlotState::Uninitialized) => return state,
        _ => {}
    }
    CollectionSlotState::Uninitialized
}

fn initialized_range_state_for_merge(
    path: &CollectionSlotStateTable,
    slot: &super::model::Place,
) -> Option<CollectionSlotState> {
    let mut range_ty = None;
    let mut saw_range = false;
    for range in path
        .initialized_ranges
        .iter()
        .filter(|range| place_covers_slot(slot, &range.storage))
    {
        saw_range = true;
        range_ty = match range_ty {
            Some(existing) => merge_type(existing, range.value_ty),
            None => Some(range.value_ty),
        };
    }
    let mut maybe_range_ty = None;
    let mut saw_maybe_range = false;
    for range in path
        .maybe_initialized_ranges
        .iter()
        .filter(|range| place_covers_slot(slot, &range.storage))
    {
        saw_maybe_range = true;
        maybe_range_ty = match maybe_range_ty {
            Some(existing) => merge_type(existing, range.value_ty),
            None => Some(range.value_ty),
        };
    }
    if saw_maybe_range {
        return Some(CollectionSlotState::MaybeInitialized(merge_optional_type(
            range_ty,
            maybe_range_ty,
        )));
    }
    if saw_range {
        Some(match range_ty {
            Some(slot_ty) => CollectionSlotState::MaybeInitialized(Some(slot_ty)),
            None => CollectionSlotState::MaybeInitialized(None),
        })
    } else {
        None
    }
}

fn merge_range_initialized_state(
    actual: TypeId,
    range_state: CollectionSlotState,
) -> CollectionSlotState {
    match range_state {
        CollectionSlotState::MaybeInitialized(range_ty) => {
            CollectionSlotState::MaybeInitialized(merge_optional_type_with_type(range_ty, actual))
        }
        other => merge_collection_slot_states(CollectionSlotState::Initialized(actual), other),
    }
}

fn merge_range_maybe_initialized_state(
    slot_ty: Option<TypeId>,
    range_state: CollectionSlotState,
) -> CollectionSlotState {
    match range_state {
        CollectionSlotState::MaybeInitialized(range_ty) => {
            CollectionSlotState::MaybeInitialized(merge_optional_type(slot_ty, range_ty))
        }
        other => {
            merge_collection_slot_states(CollectionSlotState::MaybeInitialized(slot_ty), other)
        }
    }
}

fn push_unique_range(
    out: &mut Vec<super::collection_slot_state_table::CollectionSlotInitializedRangeStateEntry>,
    range: &super::collection_slot_state_table::CollectionSlotInitializedRangeStateEntry,
) {
    if !out.iter().any(|existing| existing == range) {
        out.push(range.clone());
    }
}

pub(super) fn merge_collection_slot_states(
    left: CollectionSlotState,
    right: CollectionSlotState,
) -> CollectionSlotState {
    if left == right {
        return left;
    }
    match (left, right) {
        (CollectionSlotState::MaybeReleased, _) | (_, CollectionSlotState::MaybeReleased) => {
            CollectionSlotState::MaybeReleased
        }
        (CollectionSlotState::Released, _) | (_, CollectionSlotState::Released) => {
            CollectionSlotState::MaybeReleased
        }
        (
            CollectionSlotState::MaybeInitialized(left_ty),
            CollectionSlotState::MaybeInitialized(right_ty),
        ) => CollectionSlotState::MaybeInitialized(merge_optional_type(left_ty, right_ty)),
        (
            CollectionSlotState::MaybeInitialized(slot_ty),
            CollectionSlotState::Initialized(actual),
        )
        | (
            CollectionSlotState::Initialized(actual),
            CollectionSlotState::MaybeInitialized(slot_ty),
        ) => CollectionSlotState::MaybeInitialized(merge_optional_type_with_type(slot_ty, actual)),
        (
            CollectionSlotState::MaybeInitialized(slot_ty),
            CollectionSlotState::Uninitialized
            | CollectionSlotState::Moved(_)
            | CollectionSlotState::Dropped(_),
        )
        | (
            CollectionSlotState::Uninitialized
            | CollectionSlotState::Moved(_)
            | CollectionSlotState::Dropped(_),
            CollectionSlotState::MaybeInitialized(slot_ty),
        ) => CollectionSlotState::MaybeInitialized(slot_ty),
        (CollectionSlotState::Initialized(left_ty), CollectionSlotState::Initialized(right_ty)) => {
            CollectionSlotState::MaybeInitialized(merge_type(left_ty, right_ty))
        }
        (
            CollectionSlotState::Initialized(slot_ty),
            CollectionSlotState::Uninitialized
            | CollectionSlotState::Moved(_)
            | CollectionSlotState::Dropped(_),
        )
        | (
            CollectionSlotState::Uninitialized
            | CollectionSlotState::Moved(_)
            | CollectionSlotState::Dropped(_),
            CollectionSlotState::Initialized(slot_ty),
        ) => CollectionSlotState::MaybeInitialized(Some(slot_ty)),
        (
            CollectionSlotState::Uninitialized
            | CollectionSlotState::Moved(_)
            | CollectionSlotState::Dropped(_),
            CollectionSlotState::Uninitialized
            | CollectionSlotState::Moved(_)
            | CollectionSlotState::Dropped(_),
        ) => CollectionSlotState::Uninitialized,
    }
}

fn merge_type(left: TypeId, right: TypeId) -> Option<TypeId> {
    if left == right {
        Some(left)
    } else {
        None
    }
}

fn merge_optional_type(left: Option<TypeId>, right: Option<TypeId>) -> Option<TypeId> {
    match (left, right) {
        (Some(left), Some(right)) => merge_type(left, right),
        _ => None,
    }
}

fn merge_optional_type_with_type(left: Option<TypeId>, right: TypeId) -> Option<TypeId> {
    match left {
        Some(left) => merge_type(left, right),
        None => None,
    }
}

use alloc::vec::Vec;

use super::initialized_alias::RawCellAddressAliases;
use super::model::{
    OwnerState, OwnerStateEntry, OwnerStorageExtent, Place, PlaceProjection, StorageId,
};
use super::owner_storage_ids::StorageIds;
use super::place_utils::{places_are_mutually_exclusive_enum_paths, should_track};

mod index;
use index::OwnerIndex;

#[derive(Debug, Clone, Default)]
pub(super) struct OwnerTable {
    owners: Vec<OwnerStateEntry>,
    index: OwnerIndex,
    pub(super) storage_ids: StorageIds,
}

impl OwnerTable {
    #[cfg(test)]
    pub(super) fn oracle_snapshot(&self) -> (Vec<OwnerStateEntry>, usize) {
        (self.owners.clone(), self.storage_ids.next())
    }

    pub(super) fn entries(&self) -> &[OwnerStateEntry] {
        &self.owners
    }

    pub(super) fn into_entries(self) -> Vec<OwnerStateEntry> {
        self.owners
    }

    pub(super) fn state(&self, place: &Place) -> Option<OwnerState> {
        self.index.locate(&self.owners, place).ok().map(|i| self.owners[i].state.clone())
    }

    pub(super) fn live_extent(&self, place: &Place) -> Option<OwnerStorageExtent> {
        match self.state(place) {
            Some(OwnerState::Live { extent, .. }) => Some(extent),
            Some(
                OwnerState::NoFreeObligation
                | OwnerState::Reserved { .. }
                | OwnerState::Moved
                | OwnerState::Freed
                | OwnerState::MaybeFreed { .. },
            )
            | None => None,
        }
    }

    pub(super) fn allocate(&mut self, place: &Place) {
        self.allocate_with_extent(place, OwnerStorageExtent::Unknown);
    }

    pub(super) fn allocate_with_extent(&mut self, place: &Place, extent: OwnerStorageExtent) {
        let storage = self.storage_ids.allocate();
        self.set_state(place, OwnerState::Live { storage, extent });
    }

    pub(super) fn set_live_extent(&mut self, place: &Place, extent: OwnerStorageExtent) {
        let Some(OwnerState::Live { storage, .. }) = self.state(place) else {
            return;
        };
        self.set_state(place, OwnerState::Live { storage, extent });
    }

    pub(super) fn set_state(&mut self, place: &Place, state: OwnerState) {
        if !should_track(place) {
            return;
        }
        match self.index.locate(&self.owners, place) {
            Ok(index) => {
                // 射影の終点の型は再代入後の値に従う。索引に使う位置は同じである。
                self.owners[index].place.ty = place.ty;
                self.owners[index].state = state;
            }
            Err(position) => {
                self.owners.push(OwnerStateEntry { place: place.clone(), state });
                self.index.inserted(&self.owners, position);
            }
        }
    }

    /// 再代入前の値に属する移動・解放の記録だけを解除する。
    /// ポインタの参照先は、ポインタ自体の更新後も同じ領域を指し得る。
    pub(super) fn forget_replaced_value(&mut self, target: &Place) {
        let old_len = self.owners.len();
        self.owners.retain(|entry| {
            if !matches!(entry.state, OwnerState::Moved | OwnerState::Freed)
                || entry.place.root != target.root
            {
                return true;
            }
            match entry.place.projections.strip_prefix(target.projections.as_slice()) {
                Some(suffix) => suffix.contains(&PlaceProjection::Deref),
                None => true,
            }
        });
        if self.owners.len() != old_len {
            self.index.rebuild(&self.owners);
        }
    }

    pub(super) fn live_entries(&self) -> Vec<OwnerStateEntry> {
        self.owners
            .iter()
            .filter(|entry| {
                matches!(
                    entry.state,
                    OwnerState::Live { .. }
                        | OwnerState::Reserved { .. }
                        | OwnerState::MaybeFreed { .. }
                )
            })
            .cloned()
            .collect()
    }

    fn entries_under(
        &self,
        prefix: &Place,
        include: impl Fn(&OwnerStateEntry) -> bool,
    ) -> Vec<OwnerStateEntry> {
        let mut positions = self.index.under(&self.owners, prefix)
            .filter(|&index| include(&self.owners[index]))
            .collect::<Vec<_>>();
        positions.sort_unstable();
        positions.into_iter().map(|i| self.owners[i].clone()).collect()
    }

    pub(super) fn live_entries_under(&self, prefix: &Place) -> Vec<OwnerStateEntry> {
        self.entries_under(prefix, |entry| owner_state_is_transferable_or_reserved(&entry.state))
    }

    pub(super) fn descendant_entries(&self, prefix: &Place) -> Vec<OwnerStateEntry> {
        self.entries_under(prefix, |entry| entry.place.projections.len() > prefix.projections.len())
    }

    pub(super) fn has_descendant(&self, prefix: &Place) -> bool {
        self.index.under(&self.owners, prefix)
            .any(|i| self.owners[i].place.projections.len() > prefix.projections.len())
    }

    pub(super) fn sibling_enum_payload_places(
        &self,
        scrutinee: &Place,
        selected_variant: &str,
    ) -> Vec<Place> {
        let mut positions = self.index.under(&self.owners, scrutinee)
            .filter(|&i| matches!(
                self.owners[i].place.projections.get(scrutinee.projections.len()),
                Some(PlaceProjection::EnumPayload { variant }) if variant != selected_variant
            ))
            .collect::<Vec<_>>();
        positions.sort_unstable();
        positions.into_iter().map(|i| self.owners[i].place.clone()).collect()
    }

    pub(super) fn has_transferable_owner(&self, place: &Place) -> bool {
        self.index.under(&self.owners, place).any(|i| {
            matches!(self.owners[i].state, OwnerState::Live { .. } | OwnerState::MaybeFreed { .. })
        })
    }

    pub(super) fn has_tracked_state_under(&self, place: &Place) -> bool {
        self.index.under(&self.owners, place).next().is_some()
    }

    pub(super) fn merge_paths(paths: &[OwnerTable]) -> Self {
        let mut out = OwnerTable::default();
        out.storage_ids = StorageIds::for_merge(paths.iter().map(|path| &path.storage_ids));
        // 最初に出現した順に全経路を統合する。位置の重複判定には出力の索引を使う。
        for entry in paths.iter().flat_map(|path| path.entries()) {
            let place = &entry.place;
            if out.index.locate(&out.owners, place).is_ok() {
                continue;
            }
            let mut states = paths.iter().filter_map(|path| {
                path.state_for_variant_merge(place).map(|state| (&path.storage_ids, state))
            });
            if let Some((path, state)) = states.next() {
                let mut merged = out.storage_ids.import(path, state);
                for (path, state) in states {
                    let state = out.storage_ids.import(path, state);
                    merged = merge_owner_states(merged, state, &mut out.storage_ids);
                }
                out.set_state(place, merged);
            }
        }
        out
    }

    pub(super) fn merge_paths_with_raw_aliases(
        paths: &[OwnerTable],
        raw_aliases: &RawCellAddressAliases,
    ) -> Self {
        // 単独の位置の別名集合では正規化の前後で起点と射影が等しい。
        if !raw_aliases.has_nontrivial_raw_address_alias_group() {
            return Self::merge_paths(paths);
        }
        let canonical_paths = paths
            .iter()
            .map(|path| path.canonicalize_raw_owner_aliases(raw_aliases))
            .collect::<Vec<_>>();
        Self::merge_paths(&canonical_paths)
    }

    fn canonicalize_raw_owner_aliases(&self, raw_aliases: &RawCellAddressAliases) -> Self {
        let mut out = OwnerTable::default();
        out.storage_ids = self.storage_ids.clone();
        let roots = raw_aliases.aliased_roots();
        for entry in &self.owners {
            if !roots.contains(&entry.place.root) {
                out.set_state(&entry.place, entry.state.clone());
                continue;
            }
            let aliases = raw_aliases.aliases_for(&entry.place);
            let place = if place_has_raw_owner_projection(&entry.place) || aliases.len() > 1 {
                self.canonical_owner_alias_for_entry(raw_aliases, entry, aliases)
            } else {
                entry.place.clone()
            };
            let state = match out.state(&place) {
                Some(existing) => {
                    merge_owner_states(existing, entry.state.clone(), &mut out.storage_ids)
                }
                None => entry.state.clone(),
            };
            out.set_state(&place, state);
        }
        out
    }

    fn canonical_owner_alias_for_entry(
        &self,
        raw_aliases: &RawCellAddressAliases,
        entry: &OwnerStateEntry,
        aliases: Vec<Place>,
    ) -> Place {
        if aliases
            .iter()
            .any(|alias| places_are_mutually_exclusive_enum_paths(&entry.place, alias))
        {
            return entry.place.clone();
        }
        if let Some(alias) = best_available_owner_alias(self, &aliases) {
            return alias;
        }
        if owner_state_is_transferable_or_reserved(&entry.state) {
            return entry.place.clone();
        }
        let canonical = raw_aliases.canonicalize_owner_cell_address(&entry.place);
        if places_are_mutually_exclusive_enum_paths(&entry.place, &canonical) {
            entry.place.clone()
        } else {
            canonical
        }
    }

    fn state_for_variant_merge(&self, place: &Place) -> Option<OwnerState> {
        if let Some(state) = self.state(place) {
            return Some(state);
        }
        if self.has_sibling_enum_payload_state(place) {
            return None;
        }
        Some(OwnerState::NoFreeObligation)
    }

    fn has_sibling_enum_payload_state(&self, place: &Place) -> bool {
        self.index.has_sibling(&self.owners, place)
    }
}

fn place_has_raw_owner_projection(place: &Place) -> bool {
    place.projections.iter().any(|projection| {
        matches!(
            projection,
            PlaceProjection::Deref | PlaceProjection::StorageOffset(_)
        )
    })
}

fn best_available_owner_alias(owners: &OwnerTable, aliases: &[Place]) -> Option<Place> {
    let mut best: Option<(u8, usize, Place)> = None;
    for (index, alias) in aliases.iter().enumerate() {
        let Some(rank) = owners
            .state(alias)
            .as_ref()
            .and_then(owner_state_alias_availability_rank)
        else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|(best_rank, best_index, _)| (rank, index) < (*best_rank, *best_index))
        {
            best = Some((rank, index, alias.clone()));
        }
    }
    best.map(|(_, _, alias)| alias)
}

fn owner_state_alias_availability_rank(state: &OwnerState) -> Option<u8> {
    match state {
        OwnerState::Live { .. } | OwnerState::MaybeFreed { .. } => Some(0),
        OwnerState::Reserved { .. } => Some(1),
        OwnerState::NoFreeObligation | OwnerState::Moved | OwnerState::Freed => None,
    }
}

fn owner_state_is_transferable_or_reserved(state: &OwnerState) -> bool {
    matches!(
        state,
        OwnerState::Live { .. } | OwnerState::MaybeFreed { .. } | OwnerState::Reserved { .. }
    )
}

fn merge_owner_states(left: OwnerState, right: OwnerState, storage_ids: &mut StorageIds) -> OwnerState {
    if left == right {
        return left;
    }
    match (left, right) {
        (
            OwnerState::Reserved {
                storage: left_storage,
            },
            OwnerState::Reserved {
                storage: right_storage,
            },
        ) => OwnerState::Reserved {
            storage: merge_maybe_storage(left_storage, right_storage),
        },
        (OwnerState::Reserved { storage }, _) | (_, OwnerState::Reserved { storage }) => {
            OwnerState::Reserved { storage }
        }
        (
            OwnerState::Live {
                storage: left_storage,
                extent: left_extent,
            },
            OwnerState::Live {
                storage: right_storage,
                extent: right_extent,
            },
        ) if left_storage == right_storage => OwnerState::Live {
            storage: left_storage,
            extent: merge_owner_extents(left_extent, right_extent),
        },
        (OwnerState::Live { storage: left, .. }, OwnerState::Live { storage: right, .. }) => {
            OwnerState::Live {
                storage: storage_ids.join(left, right),
                extent: OwnerStorageExtent::Unknown,
            }
        }
        (OwnerState::NoFreeObligation, OwnerState::Freed)
        | (OwnerState::Freed, OwnerState::NoFreeObligation)
        | (OwnerState::NoFreeObligation, OwnerState::Moved)
        | (OwnerState::Moved, OwnerState::NoFreeObligation)
        | (OwnerState::Moved, OwnerState::Freed)
        | (OwnerState::Freed, OwnerState::Moved) => OwnerState::NoFreeObligation,
        (OwnerState::Live { storage, .. }, OwnerState::NoFreeObligation)
        | (OwnerState::NoFreeObligation, OwnerState::Live { storage, .. })
        | (OwnerState::Live { storage, .. }, OwnerState::Moved)
        | (OwnerState::Moved, OwnerState::Live { storage, .. })
        | (OwnerState::Live { storage, .. }, OwnerState::Freed)
        | (OwnerState::Freed, OwnerState::Live { storage, .. }) => OwnerState::MaybeFreed {
            storage: Some(storage),
        },
        (
            OwnerState::MaybeFreed {
                storage: left_storage,
            },
            OwnerState::MaybeFreed {
                storage: right_storage,
            },
        ) => OwnerState::MaybeFreed {
            storage: merge_optional_inputs(left_storage, right_storage, storage_ids),
        },
        (
            OwnerState::MaybeFreed {
                storage: maybe_storage,
            },
            OwnerState::NoFreeObligation | OwnerState::Moved | OwnerState::Freed,
        )
        | (
            OwnerState::NoFreeObligation | OwnerState::Moved | OwnerState::Freed,
            OwnerState::MaybeFreed {
                storage: maybe_storage,
            },
        ) => OwnerState::MaybeFreed {
            storage: maybe_storage,
        },
        (
            OwnerState::MaybeFreed {
                storage: maybe_storage,
            },
            OwnerState::Live { storage, .. },
        )
        | (
            OwnerState::Live { storage, .. },
            OwnerState::MaybeFreed {
                storage: maybe_storage,
            },
        ) => OwnerState::MaybeFreed {
            storage: merge_optional_inputs(maybe_storage, Some(storage), storage_ids),
        },
        (OwnerState::NoFreeObligation, OwnerState::NoFreeObligation) => {
            OwnerState::NoFreeObligation
        }
        (OwnerState::Moved, OwnerState::Moved) => OwnerState::Moved,
        (OwnerState::Freed, OwnerState::Freed) => OwnerState::Freed,
    }
}

fn merge_maybe_storage(left: Option<StorageId>, right: Option<StorageId>) -> Option<StorageId> {
    match (left, right) {
        (Some(left), Some(right)) if left == right => Some(left),
        _ => None,
    }
}

/// 所有者を含まない経路があっても、所有者を含み得る経路の仮引数は特定できる。
/// 由来が不明な経路が一つでも残る場合、解放義務を引数だけに帰属させない。
fn merge_optional_inputs(
    left: Option<StorageId>,
    right: Option<StorageId>,
    storage_ids: &mut StorageIds,
) -> Option<StorageId> {
    if left == right {
        return left;
    }
    storage_ids.join_inputs(left?, right?)
}

fn merge_owner_extents(left: OwnerStorageExtent, right: OwnerStorageExtent) -> OwnerStorageExtent {
    if left == right {
        left
    } else {
        OwnerStorageExtent::Unknown
    }
}

#[cfg(test)]
mod canonical_alias_tests {
    use super::*;
    use crate::resource::model::ResourceId;
    use crate::types::TypeId;
    use alloc::string::String;

    fn payload(variant: &str) -> Place {
        Place::temporary(ResourceId(1), TypeId(1)).with_projection(
            PlaceProjection::EnumPayload {
                variant: String::from(variant),
            },
            TypeId(2),
        )
    }

    #[test]
    fn exclusive_payloads_do_not_fold_through_a_common_raw_alias() {
        let ok = payload("Result::Ok");
        let err = payload("Result::Err");
        let common = Place::temporary(ResourceId(2), TypeId(2));
        let mut aliases = RawCellAddressAliases::default();
        aliases.copy_explicit_raw_address_alias(&ok, &common);
        aliases.copy_explicit_raw_address_alias_preserving_target(&err, &common);

        let mut owners = OwnerTable::default();
        owners.set_state(&ok, OwnerState::NoFreeObligation);
        owners.set_state(&err, OwnerState::NoFreeObligation);
        owners.allocate(&common);

        let canonical = owners.canonicalize_raw_owner_aliases(&aliases);
        assert_eq!(canonical.state(&ok), Some(OwnerState::NoFreeObligation));
        assert_eq!(canonical.state(&err), Some(OwnerState::NoFreeObligation));
        assert!(matches!(
            canonical.state(&common),
            Some(OwnerState::Live { .. })
        ));
    }
}

#[cfg(test)]
mod optional_inputs {
    use super::*;

    #[test]
    fn optional_inputs_keep_only_proven_argument_origins() {
        let mut ids = StorageIds::default();
        let a = ids.allocate();
        let b = ids.allocate();
        let other = ids.allocate();
        ids.track_inputs([a, b].into_iter());
        let optional = |storage| OwnerState::MaybeFreed { storage };
        let live = |storage| OwnerState::Live {
            storage,
            extent: OwnerStorageExtent::Unknown,
        };
        let expected = ids.join(a, b);
        for state in [live(b), optional(Some(b))] {
            for (left, right) in [
                (optional(Some(a)), state.clone()),
                (state, optional(Some(a))),
            ] {
                assert_eq!(merge_owner_states(left, right, &mut ids), optional(Some(expected)));
            }
        }
        for uncertain in [optional(None), optional(Some(other)), live(other)] {
            assert_eq!(
                merge_owner_states(optional(Some(a)), uncertain, &mut ids),
                optional(None)
            );
        }
    }
}

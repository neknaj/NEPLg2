use alloc::collections::BTreeSet;

use super::initialized_alias::RawCellAddressAliases;
use super::model::{OwnerState, OwnerStateEntry, Place, PlaceProjection};
use super::owner_raw_view::RawAddressViewTable;
use super::owner_state::OwnerTable;
use super::place_utils::{place_with_suffix, should_track};
use super::storage_origin::StorageOriginTable;

fn direct(place: &Place) -> bool {
    place.projections.iter().all(|projection| {
        matches!(
            projection,
            PlaceProjection::Field { .. }
                | PlaceProjection::TupleField { .. }
                | PlaceProjection::EnumPayload { .. }
        )
    })
}

/// 同一の構造体または列挙型に属する、互いに包含関係のない移動元を記録する。
/// 間接参照を含まないため、移動後にも各要素の相対位置は変わらない。
pub(super) struct LeafTransfer<'a> {
    pub(super) source: &'a Place,
    target: &'a Place,
    suffixes: BTreeSet<&'a [PlaceProjection]>,
}

impl<'a> LeafTransfer<'a> {
    fn new(
        source: &'a Place,
        target: &'a Place,
        entries: &'a [OwnerStateEntry],
        views: &RawAddressViewTable,
    ) -> Option<Self> {
        if entries.len() < 16
            || source.root == target.root
            || !should_track(target)
            || !direct(target)
        {
            return None;
        }
        let mut suffixes = BTreeSet::new();
        for entry in entries {
            if !direct(&entry.place) || views.contains(&entry.place) {
                return None;
            }
            let suffix = entry.place.suffix_after(source)?;
            match entry.state {
                OwnerState::NoFreeObligation => continue,
                OwnerState::Live { .. } | OwnerState::MaybeFreed { .. } => {}
                _ => return None,
            }
            if suffix.is_empty() || !suffixes.insert(suffix) {
                return None;
            }
        }
        // 辞書順では、ある位置の子孫はその直後に連続して現れる。
        if suffixes
            .iter()
            .zip(suffixes.iter().skip(1))
            .any(|(left, right)| right.starts_with(left))
        {
            return None;
        }
        Some(Self {
            source,
            target,
            suffixes,
        })
    }

    pub(super) fn touches_root(&self, place: &Place) -> bool {
        place.root == self.source.root || place.root == self.target.root
    }

    pub(super) fn covers(&self, place: &Place) -> bool {
        let Some(suffix) = place
            .suffix_after(self.source)
            .or_else(|| place.suffix_after(self.target))
        else {
            return false;
        };
        (1..=suffix.len()).any(|len| self.suffixes.contains(&suffix[..len]))
    }

    pub(super) fn supports_group(&self, group: &[Place]) -> bool {
        group
            .iter()
            .all(|place| !self.touches_root(place) || (group.len() == 1 && direct(place)))
    }

    pub(super) fn supports_mark(&self, place: &Place) -> bool {
        !self.touches_root(place) || direct(place)
    }
}

/// 各要素が単独の別名集合を持つとき、移動した部分木の削除を一回の走査にまとめる。
/// 分岐、別名の失効、未使用の診断に依存する場合は逐次処理に委ねる。
pub(super) fn transfer_independent_leaves(
    owners: &mut OwnerTable,
    aliases: &mut RawCellAddressAliases,
    views: &RawAddressViewTable,
    origins: &mut StorageOriginTable,
    source: &Place,
    target: &Place,
    entries: &[OwnerStateEntry],
) -> bool {
    let Some(batch) = LeafTransfer::new(source, target, entries, views) else {
        return false;
    };
    if !aliases.can_transfer_leaves(&batch) || !origins.can_transfer_leaves(&batch) {
        return false;
    }
    aliases.clear_transferred_leaves(&batch);
    origins.clear_transferred_leaves(&batch);
    for entry in entries {
        let suffix = &entry.place.projections[source.projections.len()..];
        let destination = place_with_suffix(target, suffix, entry.place.ty);
        if matches!(entry.state, OwnerState::NoFreeObligation) {
            owners.set_state(&destination, OwnerState::NoFreeObligation);
            continue;
        }
        owners.set_state(&entry.place, OwnerState::Moved);
        owners.set_state(&destination, entry.state.clone());
        aliases.transfer_cleared_leaf(&entry.place, &destination);
    }
    true
}

#[cfg(test)]
mod tests;

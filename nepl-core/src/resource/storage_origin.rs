extern crate alloc;

use alloc::vec::Vec;

use super::model::{Place, PlaceProjection, StorageOrigin, StorageOriginEntry};
use super::owner_leaf_transfer::LeafTransfer;
use super::place_utils::{
    place_suffix_after_prefix, place_with_suffix, push_unique_place, replace_place_prefix,
    should_track,
};

#[derive(Debug, Clone, Default)]
pub(super) struct StorageOriginTable {
    origins: Vec<StorageOriginEntry>,
    origin_sources: Vec<StorageOriginSourceEntry>,
}

#[derive(Debug, Clone)]
struct StorageOriginSourceEntry {
    place: Place,
    source: Place,
}

struct TranslatedStorageOrigin {
    place: Place,
    origin: StorageOrigin,
    source: Place,
}

impl StorageOriginTable {
    #[cfg(test)]
    pub(super) fn oracle_snapshot(&self) -> (Vec<StorageOriginEntry>, Vec<(Place, Place)>) {
        (
            self.origins.clone(),
            self.origin_sources
                .iter()
                .map(|entry| (entry.place.clone(), entry.source.clone()))
                .collect(),
        )
    }

    #[cfg(test)]
    pub(super) fn mark_origin_source_for_oracle(&mut self, place: &Place, source: Place) {
        self.set_origin_source(place, source);
    }

    pub(super) fn origin(&self, place: &Place) -> Option<StorageOrigin> {
        self.origins
            .iter()
            .filter_map(|entry| {
                place_suffix_after_prefix(place, &entry.place)
                    .filter(|suffix| storage_origin_suffix_preserves_owner_identity(suffix))
                    .map(|_| (entry.origin, entry.place.projections.len()))
            })
            .max_by_key(|(_, projection_len)| *projection_len)
            .map(|(origin, _)| origin)
    }

    pub(super) fn expects_owned(&self, place: &Place) -> bool {
        matches!(self.origin(place), Some(StorageOrigin::Owned))
    }

    pub(super) fn expects_owned_under(&self, place: &Place) -> bool {
        self.origins.iter().any(|entry| {
            matches!(entry.origin, StorageOrigin::Owned)
                && place_suffix_after_prefix(&entry.place, place)
                    .is_some_and(|suffix| storage_origin_suffix_preserves_owner_identity(&suffix))
        })
    }

    pub(super) fn entries_under(&self, place: &Place) -> Vec<StorageOriginEntry> {
        let mut entries = Vec::new();
        if let Some(origin) = self.origin(place) {
            entries.push(StorageOriginEntry {
                place: place.clone(),
                origin,
            });
        }
        for entry in &self.origins {
            if entry.place == *place {
                continue;
            }
            if place_suffix_after_prefix(&entry.place, place)
                .is_some_and(|suffix| storage_origin_suffix_preserves_owner_identity(&suffix))
                && !entries.iter().any(|existing| existing.place == entry.place)
            {
                entries.push(entry.clone());
            }
        }
        entries
    }

    pub(super) fn origin_source(&self, place: &Place) -> Option<Place> {
        self.origin_sources
            .iter()
            .filter_map(|entry| {
                place_suffix_after_prefix(place, &entry.place)
                    .filter(|suffix| storage_origin_suffix_preserves_owner_identity(suffix))
                    .map(|suffix| {
                        (
                            place_with_suffix(&entry.source, &suffix, place.ty),
                            entry.place.projections.len(),
                        )
                    })
            })
            .max_by_key(|(_, projection_len)| *projection_len)
            .map(|(source, _)| source)
    }

    pub(super) fn has_origin_source_under(&self, place: &Place, source: &Place) -> bool {
        self.origin_sources.iter().any(|entry| {
            place_suffix_after_prefix(&entry.place, place)
                .is_some_and(|suffix| storage_origin_suffix_preserves_owner_identity(&suffix))
                && places_overlap_source(&entry.source, source)
        })
    }

    pub(super) fn mark_owned(&mut self, place: &Place) {
        self.set_origin(place, StorageOrigin::Owned);
    }

    pub(super) fn mark_origin(&mut self, place: &Place, origin: StorageOrigin) {
        self.set_origin(place, origin);
    }

    pub(super) fn copy_origin(&mut self, source: &Place, target: &Place) {
        if source == target {
            return;
        }
        let origins = self.translated_origins_with_sources(source, target);
        self.clear(target);
        for entry in origins {
            self.set_origin(&entry.place, entry.origin);
            self.set_origin_source(&entry.place, entry.source);
        }
    }

    // 集約値の移動で元の位置の記録がなくなると、各要素の移動は先の記録を
    // 消去するだけになる。祖先の記録から元の位置を復元できる場合は除く。
    pub(super) fn can_transfer_leaves(&self, batch: &LeafTransfer<'_>) -> bool {
        !self
            .origins
            .iter()
            .any(|entry| entry.place.root == batch.source.root)
    }

    pub(super) fn clear_transferred_leaves(&mut self, batch: &LeafTransfer<'_>) {
        self.origins.retain(|entry| !batch.covers(&entry.place));
        self.origin_sources
            .retain(|entry| !batch.covers(&entry.place));
    }

    pub(super) fn move_origin(&mut self, source: &Place, target: &Place) {
        if source == target {
            return;
        }
        let origins = self.translated_origins_with_sources(source, target);
        self.clear(source);
        self.clear(target);
        if origins.len() >= 16 && origins.iter().all(|entry| should_track(&entry.place)) {
            let mut places = origins
                .iter()
                .map(|entry| entry.place.projections.as_slice())
                .collect::<Vec<_>>();
            places.sort_unstable();
            if !places.windows(2).any(|pair| pair[1].starts_with(pair[0])) {
                self.origins
                    .extend(origins.into_iter().map(|entry| StorageOriginEntry {
                        place: entry.place,
                        origin: entry.origin,
                    }));
                return;
            }
        }
        for entry in origins {
            self.set_origin(&entry.place, entry.origin);
        }
    }

    pub(super) fn clear(&mut self, place: &Place) {
        self.origins
            .retain(|entry| place_suffix_after_prefix(&entry.place, place).is_none());
        self.origin_sources
            .retain(|entry| place_suffix_after_prefix(&entry.place, place).is_none());
    }

    // 互いに交わらない位置に出自だけを記録した場合、祖先の探索も
    // 子孫の消去も不要になる。出力は各位置の最初の出現順を維持する。
    fn merge_leaf_origins(paths: &[Self]) -> Option<Self> {
        use alloc::collections::BTreeMap;
        if paths.iter().any(|path| !path.origin_sources.is_empty())
            || paths.iter().map(|path| path.origins.len()).sum::<usize>() < 64
        {
            return None;
        }
        let mut out = Self::default();
        let mut index = BTreeMap::new();
        for entry in paths.iter().flat_map(|path| &path.origins) {
            let place = &entry.place;
            let key = (&place.root, place.projections.as_slice());
            let position = *index.entry(key).or_insert_with(|| {
                out.origins.push(entry.clone());
                out.origins.len() - 1
            });
            let existing = &mut out.origins[position];
            if existing.place.ty != place.ty {
                return None;
            }
            existing.origin = merge_storage_origins(Some(existing.origin), Some(entry.origin))?;
        }
        if index
            .keys()
            .zip(index.keys().skip(1))
            .any(|((a, x), (b, y))| a == b && y.starts_with(x))
        {
            return None;
        }
        Some(out)
    }

    pub(super) fn merge_paths(paths: &[StorageOriginTable]) -> Self {
        Self::merge_leaf_origins(paths).unwrap_or_else(|| Self::merge_paths_direct(paths))
    }

    fn merge_paths_direct(paths: &[Self]) -> Self {
        let mut places = Vec::new();
        for path in paths {
            for entry in &path.origins {
                push_unique_place(&mut places, &entry.place);
            }
        }

        let mut out = StorageOriginTable::default();
        for place in places {
            let origin = paths.iter().fold(None, |left, path| {
                merge_storage_origins(left, path.origin(&place))
            });
            if let Some(origin) = origin {
                out.set_origin(&place, origin);
                if let Some(source) = merge_origin_sources(paths, &place) {
                    out.set_origin_source(&place, source);
                }
            }
        }
        out
    }

    fn set_origin(&mut self, place: &Place, origin: StorageOrigin) {
        if !should_track(place) {
            return;
        }
        self.clear(place);
        self.origins.push(StorageOriginEntry {
            place: place.clone(),
            origin,
        });
    }

    fn set_origin_source(&mut self, place: &Place, source: Place) {
        if !should_track(place) {
            return;
        }
        self.origin_sources
            .retain(|entry| place_suffix_after_prefix(&entry.place, place).is_none());
        self.origin_sources.push(StorageOriginSourceEntry {
            place: place.clone(),
            source,
        });
    }

    fn translated_origins_with_sources(
        &self,
        source: &Place,
        target: &Place,
    ) -> Vec<TranslatedStorageOrigin> {
        let mut origins = self
            .origins
            .iter()
            .filter_map(|entry| {
                let suffix = place_suffix_after_prefix(&entry.place, source)?;
                storage_origin_suffix_preserves_owner_identity(&suffix)
                    .then(|| replace_place_prefix(&entry.place, source, target))
                    .flatten()
                    .map(|place| {
                        let source = self
                            .origin_source(&entry.place)
                            .unwrap_or_else(|| entry.place.clone());
                        TranslatedStorageOrigin {
                            place,
                            origin: entry.origin,
                            source,
                        }
                    })
            })
            .collect::<Vec<_>>();
        if origins.is_empty() {
            if let Some(origin) = self.origin(source) {
                origins.push(TranslatedStorageOrigin {
                    place: target.clone(),
                    origin,
                    source: self.origin_source(source).unwrap_or_else(|| source.clone()),
                });
            }
        }
        origins
    }
}

fn storage_origin_suffix_preserves_owner_identity(suffix: &[PlaceProjection]) -> bool {
    !suffix
        .iter()
        .any(|projection| matches!(projection, PlaceProjection::Deref))
}

fn places_overlap_source(left: &Place, right: &Place) -> bool {
    left == right
        || place_suffix_after_prefix(left, right).is_some()
        || place_suffix_after_prefix(right, left).is_some()
}

fn merge_storage_origins(
    left: Option<StorageOrigin>,
    right: Option<StorageOrigin>,
) -> Option<StorageOrigin> {
    match (left, right) {
        (Some(StorageOrigin::Owned), _) | (_, Some(StorageOrigin::Owned)) => {
            Some(StorageOrigin::Owned)
        }
        (Some(StorageOrigin::Internal), _) | (_, Some(StorageOrigin::Internal)) => {
            Some(StorageOrigin::Internal)
        }
        (Some(StorageOrigin::Unmanaged), _) | (_, Some(StorageOrigin::Unmanaged)) => {
            Some(StorageOrigin::Unmanaged)
        }
        (None, None) => None,
    }
}

fn merge_origin_sources(paths: &[StorageOriginTable], place: &Place) -> Option<Place> {
    let mut merged = None;
    for path in paths {
        if path.origin(place).is_none() {
            continue;
        }
        let source = path.origin_source(place)?;
        match &merged {
            Some(existing) if existing != &source => return None,
            Some(_) => {}
            None => merged = Some(source),
        }
    }
    merged
}

#[cfg(test)]
mod independent_origin_tests {
    use super::*;
    use crate::resource::model::ResourceId;
    use crate::types::TypeId;

    fn field(id: usize, index: usize) -> Place {
        Place::temporary(ResourceId(id), TypeId(1)).with_projection(
            PlaceProjection::Field {
                index,
                offset_bytes: index * 4,
            },
            TypeId(2),
        )
    }

    #[test]
    fn disjoint_origins_match_individual_moves_and_path_merges() {
        let mut a = StorageOriginTable::default();
        let mut b = StorageOriginTable::default();
        for index in 0..96 {
            let src = field(1, index);
            a.mark_origin(&src, StorageOrigin::Internal);
            if index % 2 == 0 {
                b.mark_owned(&src);
            }
            b.mark_origin(&field(2, index), StorageOrigin::Unmanaged);
        }
        let mut sequential = a.clone();
        for index in 0..96 {
            sequential.move_origin(&field(1, index), &field(2, index));
        }
        a.move_origin(
            &Place::temporary(ResourceId(1), TypeId(1)),
            &Place::temporary(ResourceId(2), TypeId(1)),
        );
        assert_eq!(a.oracle_snapshot(), sequential.oracle_snapshot());
        for paths in [[a.clone(), b.clone()], [b.clone(), a.clone()]] {
            let fast = StorageOriginTable::merge_leaf_origins(&paths).unwrap();
            let slow = StorageOriginTable::merge_paths_direct(&paths);
            assert_eq!(fast.oracle_snapshot(), slow.oracle_snapshot());
        }
        let mut ancestor = StorageOriginTable::default();
        ancestor.mark_owned(&Place::temporary(ResourceId(2), TypeId(1)));
        assert!(StorageOriginTable::merge_leaf_origins(&[ancestor, a.clone()]).is_none());
        a.mark_origin_source_for_oracle(&field(2, 4), field(1, 4));
        assert!(StorageOriginTable::merge_leaf_origins(&[a, b]).is_none());
    }
}

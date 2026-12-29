use alloc::boxed::Box;
use alloc::vec::Vec;

use super::model::{OwnerStorageExtent, Place, ResourceConditionFact};
use super::place_utils::{place_suffix_after_prefix, replace_place_prefix};

mod initialized_prefix;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PendingRawRealloc {
    pub(super) origin: Place,
    pub(super) source: Place,
    pub(super) storage_source: Place,
    pub(super) result: Place,
    pub(super) new_extent: OwnerStorageExtent,
    pub(super) copied_bytes: Option<Box<Place>>,
    pub(super) collection_managed_non_copy_cells: Vec<Place>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CertifiedRawStorageRelocation {
    source: Place,
    result: Place,
    new_extent: OwnerStorageExtent,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct PendingRawReallocs {
    entries: Vec<PendingRawRealloc>,
    certified_relocations: Vec<CertifiedRawStorageRelocation>,
    certified_releases: Vec<Place>,
    initialized_prefix: Option<Box<initialized_prefix::InitializedPrefix>>,
}

impl PendingRawReallocs {
    pub(super) fn mark(
        &mut self,
        source: &Place,
        storage_source: &Place,
        result: &Place,
        new_extent: OwnerStorageExtent,
        collection_managed_non_copy_cells: Vec<Place>,
    ) {
        self.mark_transfer(
            source, storage_source, result, new_extent, None, collection_managed_non_copy_cells,
        );
    }

    pub(super) fn mark_transfer(
        &mut self,
        source: &Place,
        storage_source: &Place,
        result: &Place,
        new_extent: OwnerStorageExtent,
        copied_bytes: Option<Place>,
        collection_managed_non_copy_cells: Vec<Place>,
    ) {
        self.initialized_prefix = None;
        self.remove_origin(result);
        self.remove_result_at_or_below(result);
        self.entries.push(PendingRawRealloc {
            origin: result.clone(),
            source: source.clone(),
            storage_source: storage_source.clone(),
            result: result.clone(),
            new_extent,
            copied_bytes: copied_bytes.map(Box::new),
            collection_managed_non_copy_cells,
        });
    }

    pub(super) fn copy_result(&mut self, source: &Place, target: &Place) {
        if source == target {
            return;
        }
        let copies = self
            .entries
            .iter()
            .filter_map(|entry| {
                let result = replace_place_prefix(&entry.result, source, target)?;
                Some(PendingRawRealloc {
                    origin: entry.origin.clone(),
                    source: entry.source.clone(),
                    storage_source: entry.storage_source.clone(),
                    result,
                    new_extent: entry.new_extent.clone(),
                    copied_bytes: entry.copied_bytes.clone(),
                    collection_managed_non_copy_cells: entry
                        .collection_managed_non_copy_cells
                        .clone(),
                })
            })
            .collect::<Vec<_>>();
        let certified_copies = self
            .certified_relocations
            .iter()
            .filter_map(|entry| {
                let result = replace_place_prefix(&entry.result, source, target)?;
                Some(CertifiedRawStorageRelocation {
                    source: entry.source.clone(),
                    result,
                    new_extent: entry.new_extent.clone(),
                })
            })
            .collect::<Vec<_>>();
        self.remove_result_at_or_below(target);
        for entry in copies {
            self.push_unique_entry(entry);
        }
        for entry in certified_copies {
            self.push_unique_certified_relocation(entry);
        }
    }

    pub(super) fn clear_result(&mut self, result: &Place) {
        self.remove_result_at_or_below(result);
    }

    pub(super) fn take_for_result(&mut self, result: &Place) -> Option<PendingRawRealloc> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.result == *result)
            .cloned()?;
        self.remove_origin(&entry.origin);
        Some(entry)
    }

    pub(super) fn certify_success(
        &mut self,
        source: &Place,
        result: &Place,
        new_extent: OwnerStorageExtent,
    ) {
        self.push_unique_certified_relocation(CertifiedRawStorageRelocation {
            source: source.clone(),
            result: result.clone(),
            new_extent,
        });
    }

    pub(super) fn certified_storage_relocation_available(
        &self,
        source: &Place,
        result: &Place,
    ) -> bool {
        self.certified_relocations
            .iter()
            .any(|entry| entry.source == *source && entry.result == *result)
    }

    pub(super) fn consume_certified_storage_relocation(
        &mut self,
        source: &Place,
        result: &Place,
    ) -> Option<OwnerStorageExtent> {
        let index = self
            .certified_relocations
            .iter()
            .position(|entry| entry.source == *source && entry.result == *result)?;
        Some(self.certified_relocations.remove(index).new_extent)
    }

    pub(super) fn certify_release(&mut self, storage: &Place) {
        self.push_unique_certified_release(storage);
    }

    pub(super) fn certified_storage_release_available(&self, storage: &Place) -> bool {
        self.certified_releases
            .iter()
            .any(|released| released == storage)
    }

    pub(super) fn consume_certified_storage_release(&mut self, storage: &Place) -> bool {
        let Some(index) = self
            .certified_releases
            .iter()
            .position(|released| released == storage)
        else {
            return false;
        };
        self.certified_releases.remove(index);
        true
    }

    pub(super) fn merge_paths(paths: &[PendingRawReallocs]) -> Self {
        let path_refs = paths.iter().collect::<Vec<_>>();
        Self::merge_path_refs(&path_refs)
    }

    pub(super) fn merge_path_refs(paths: &[&PendingRawReallocs]) -> Self {
        let mut out = PendingRawReallocs::default();
        for path in paths {
            for entry in &path.entries {
                let mut shared = entry.clone();
                if shared.copied_bytes.is_some() && !paths.iter().all(|branch| {
                    branch.entries.iter().any(|candidate| candidate == entry)
                }) {
                    shared.copied_bytes = None;
                }
                out.push_unique_entry(shared);
            }
        }
        if let Some(first) = paths.first() {
            if paths.iter().all(|state| state.initialized_prefix == first.initialized_prefix) {
                out.initialized_prefix = first.initialized_prefix.clone();
            }
        }
        out.certified_relocations = merge_certified_relocation_refs(paths);
        out.certified_releases = merge_certified_release_refs(paths);
        out
    }

    fn remove_origin(&mut self, origin: &Place) {
        self.entries.retain(|entry| entry.origin != *origin);
    }

    fn remove_result_at_or_below(&mut self, result: &Place) {
        self.entries
            .retain(|entry| !place_is_at_or_below(&entry.result, result));
        self.certified_relocations
            .retain(|entry| !place_is_at_or_below(&entry.result, result));
    }

    fn push_unique_entry(&mut self, entry: PendingRawRealloc) {
        if self.entries.iter().any(|existing| existing == &entry) {
            return;
        }
        self.entries.push(entry);
    }

    fn push_unique_certified_relocation(&mut self, entry: CertifiedRawStorageRelocation) {
        if self
            .certified_relocations
            .iter()
            .any(|existing| existing == &entry)
        {
            return;
        }
        self.certified_relocations.push(entry);
    }

    fn push_unique_certified_release(&mut self, storage: &Place) {
        if self
            .certified_releases
            .iter()
            .any(|existing| existing == storage)
        {
            return;
        }
        self.certified_releases.push(storage.clone());
    }
}

fn place_is_at_or_below(place: &Place, prefix: &Place) -> bool {
    place_suffix_after_prefix(place, prefix).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::model::PlaceProjection;
    use crate::types::TypeId;
    use alloc::string::ToString;

    fn field0(base: &Place) -> Place {
        base.clone().with_projection(
            PlaceProjection::Field {
                index: 0,
                offset_bytes: 0,
            },
            TypeId(1),
        )
    }

    #[test]
    fn copy_result_preserves_certified_relocation_through_aggregate_field_move() {
        let old_storage = field0(&Place::local("old_region".to_string(), TypeId(2)));
        let realloc_result = Place::local("next_raw".to_string(), TypeId(1));
        let region_tmp = Place::local("region_tmp".to_string(), TypeId(2));
        let grown = Place::local("grown".to_string(), TypeId(2));
        let mut pending = PendingRawReallocs::default();

        pending.certify_success(&old_storage, &realloc_result, OwnerStorageExtent::Unknown);
        pending.copy_result(&realloc_result, &field0(&region_tmp));
        pending.copy_result(&region_tmp, &grown);

        assert!(pending.certified_storage_relocation_available(&old_storage, &field0(&grown)));
    }

    #[test]
    fn take_for_result_preserves_distinct_raw_source_and_storage_source() {
        let raw_source = Place::local("old_raw_read".to_string(), TypeId(1));
        let storage_source = field0(&Place::local("old_region".to_string(), TypeId(2)));
        let raw_result = Place::local("realloc_result".to_string(), TypeId(1));
        let next_raw = Place::local("next_raw".to_string(), TypeId(1));
        let mut pending = PendingRawReallocs::default();

        pending.mark(
            &raw_source,
            &storage_source,
            &raw_result,
            OwnerStorageExtent::Unknown,
            Vec::new(),
        );
        pending.copy_result(&raw_result, &next_raw);
        let copied = pending.take_for_result(&next_raw).unwrap();

        assert_eq!(copied.source, raw_source);
        assert_eq!(copied.storage_source, storage_source);
    }

    #[test]
    fn copied_prefix_is_preserved_only_when_shared_by_each_path() {
        let ty = TypeId(1);
        let source = Place::local("old".to_string(), ty);
        let result = Place::local("new".to_string(), ty);
        let local = Place::local("local".to_string(), ty);
        let path = |n| {
            let mut pending = PendingRawReallocs::default();
            pending.mark_transfer(
                &source,
                &source,
                &result,
                OwnerStorageExtent::Unknown,
                Some(Place::i32_constant(n, ty)),
                Vec::new(),
            );
            pending.copy_result(&result, &local);
            pending
        };
        for (other, expected) in [
            (path(2), Some(Place::i32_constant(2, ty))),
            (path(8), None),
            (PendingRawReallocs::default(), None),
        ] {
            let mut merged = PendingRawReallocs::merge_paths(&[path(2), other]);
            let copied = merged.take_for_result(&local).unwrap();
            assert_eq!(copied.copied_bytes.as_deref(), expected.as_ref());
        }
    }

    #[test]
    fn successful_relocations_keep_only_a_shared_size() {
        let old_storage = field0(&Place::local("old_region".to_string(), TypeId(2)));
        let result = Place::local("next_raw".to_string(), TypeId(1));
        let path = |n| {
            let mut pending = PendingRawReallocs::default();
            let bytes = Place::i32_constant(n, TypeId(1));
            pending.certify_success(
                &old_storage,
                &result,
                OwnerStorageExtent::payload_bytes(&bytes),
            );
            pending
        };
        for (size, extent) in [
            (
                4,
                OwnerStorageExtent::payload_bytes(&Place::i32_constant(4, TypeId(1))),
            ),
            (8, OwnerStorageExtent::Unknown),
        ] {
            let mut merged = PendingRawReallocs::merge_paths(&[path(4), path(size)]);
            assert_eq!(
                merged.consume_certified_storage_relocation(&old_storage, &result),
                Some(extent)
            );
            assert!(!merged.certified_storage_relocation_available(&old_storage, &result));
        }
    }

    #[test]
    fn clear_result_removes_projected_relocation_under_aggregate() {
        let old_storage = field0(&Place::local("old_region".to_string(), TypeId(2)));
        let grown = Place::local("grown".to_string(), TypeId(2));
        let mut pending = PendingRawReallocs::default();

        pending.certify_success(&old_storage, &field0(&grown), OwnerStorageExtent::Unknown);
        pending.clear_result(&grown);

        assert!(!pending.certified_storage_relocation_available(&old_storage, &field0(&grown)));
    }
}

fn merge_certified_relocation_refs(
    paths: &[&PendingRawReallocs],
) -> Vec<CertifiedRawStorageRelocation> {
    let Some((first, rest)) = paths.split_first() else {
        return Vec::new();
    };
    first
        .certified_relocations
        .iter()
        .filter_map(|entry| {
            // 格納先の移送が全経路で成立しても、要求したサイズまで等しいとは限らない。
            let mut retained = entry.clone();
            for path in rest {
                let other = path
                    .certified_relocations
                    .iter()
                    .find(|other| other.source == entry.source && other.result == entry.result)?;
                if retained.new_extent != other.new_extent {
                    retained.new_extent = OwnerStorageExtent::Unknown;
                }
            }
            Some(retained)
        })
        .collect()
}

fn merge_certified_release_refs(paths: &[&PendingRawReallocs]) -> Vec<Place> {
    let Some((first, rest)) = paths.split_first() else {
        return Vec::new();
    };
    first
        .certified_releases
        .iter()
        .filter(|storage| {
            rest.iter()
                .all(|path| path.certified_releases.contains(storage))
        })
        .cloned()
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RawReallocConditionOutcome {
    Success,
    Failure,
}

pub(super) fn raw_realloc_condition_outcome(
    fact: &ResourceConditionFact,
    truthy_path: bool,
) -> Option<(&Place, RawReallocConditionOutcome)> {
    match (fact, truthy_path) {
        (ResourceConditionFact::EqZero { place }, true)
        | (ResourceConditionFact::NeZero { place }, false)
        | (ResourceConditionFact::Positive { place }, false)
        | (ResourceConditionFact::NonPositive { place }, true)
        | (ResourceConditionFact::Negative { place }, true)
        | (ResourceConditionFact::NonNegative { place }, false) => {
            Some((place, RawReallocConditionOutcome::Failure))
        }
        (ResourceConditionFact::EqZero { place }, false)
        | (ResourceConditionFact::NeZero { place }, true)
        | (ResourceConditionFact::Positive { place }, true)
        | (ResourceConditionFact::NonPositive { place }, false) => {
            Some((place, RawReallocConditionOutcome::Success))
        }
        (ResourceConditionFact::Negative { .. }, false)
        | (ResourceConditionFact::NonNegative { .. }, true)
        | (ResourceConditionFact::I32Relation { .. }, _)
        | (ResourceConditionFact::Constant(_) | ResourceConditionFact::Unknown, _)
        | (ResourceConditionFact::Any(_), _)
        | (ResourceConditionFact::All(_), _) => None,
    }
}

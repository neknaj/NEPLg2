extern crate alloc;

use crate::types::TypeId;
use alloc::vec::Vec;

use super::cell_state::CellTable;
use super::cell_state_raw_access::{address_is_identifiable, exact_address_suffix};
use super::cell_state_raw_range::InitializedRawRangeUnit;
use super::cell_state_raw_range_model::InitializedRawByteRange;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{I32ValueCondition, Place, PlaceProjection, ResourceOffset};

mod sum;

impl InitializedRawByteRange {
    pub(super) fn ends_at_start_of(
        &self,
        appended: &Self,
        aliases: &RawCellAddressAliases,
    ) -> bool {
        appended.unit == InitializedRawRangeUnit::Bytes
            && self.ends_at_address(&appended.address, aliases)
    }

    /// 転送先が確定していれば、転送の成否に依存しない先頭範囲を保存できる。
    pub(super) fn ends_at_address(
        &self,
        address: &Place,
        aliases: &RawCellAddressAliases,
    ) -> bool {
        if self.unit != InitializedRawRangeUnit::Bytes || !address_is_identifiable(address) {
            return false;
        }
        let base = aliases.canonicalize(self.address());
        let count = aliases.canonicalize_scalar(self.count());
        aliases.i32_condition_is_known_true(&count, I32ValueCondition::NonNegative)
            && appended_address_starts_at_count(address, &base, &count, aliases)
    }
}

impl CellTable {
    pub(super) fn mark_initialized_raw_byte_range_extending_appended_difference(
        &mut self,
        appended_address: &Place,
        appended_count: &Place,
        unit: InitializedRawRangeUnit,
        ty: TypeId,
        raw_aliases: &RawCellAddressAliases,
    ) {
        let composed = self.initialized_raw_byte_ranges_by_appended_difference(
            appended_address,
            appended_count,
            unit,
            ty,
            raw_aliases,
        );
        self.mark_initialized_raw_byte_range(appended_address, appended_count, unit, ty);
        self.extend_initialized_raw_byte_ranges(composed);
    }

    fn initialized_raw_byte_ranges_by_appended_difference(
        &self,
        appended_address: &Place,
        appended_count: &Place,
        unit: InitializedRawRangeUnit,
        ty: TypeId,
        raw_aliases: &RawCellAddressAliases,
    ) -> Vec<InitializedRawByteRange> {
        let appended_address = raw_aliases.canonicalize(appended_address);
        let mut composed = Vec::new();
        let difference_sources = raw_aliases.i32_difference_sources(appended_count);
        for (total_count, prefix_count) in difference_sources {
            let prefix_count = raw_aliases.canonicalize_scalar(&prefix_count);
            for prefix in &self.initialized_raw_byte_ranges {
                if prefix.unit() != unit || prefix.ty() != ty {
                    continue;
                }
                let prefix_address = raw_aliases.canonicalize(prefix.address());
                let candidate_count = raw_aliases.canonicalize_scalar(prefix.count());
                let count_matches = candidate_count == prefix_count;
                let starts = count_matches
                    && appended_address_starts_at_count(
                        &appended_address,
                        &prefix_address,
                        &prefix_count,
                        raw_aliases,
                    );
                if !count_matches {
                    continue;
                }
                if !starts {
                    continue;
                }
                composed.push(InitializedRawByteRange {
                    address: prefix_address,
                    count: total_count.clone(),
                    unit,
                    ty,
                });
            }
        }
        composed
    }
}

fn appended_address_starts_at_count(
    appended_address: &Place,
    prefix_address: &Place,
    prefix_count: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> bool {
    let Some(suffix) = exact_address_suffix(appended_address, prefix_address) else {
        return false;
    };
    match suffix {
        [] => raw_aliases.i32_value(prefix_count) == Some(0),
        [PlaceProjection::StorageOffset(ResourceOffset::Symbolic { place })] => {
            raw_aliases.canonicalize_scalar(place) == *prefix_count
        }
        [PlaceProjection::StorageOffset(ResourceOffset::Known(offset))] => {
            raw_aliases
                .i32_value(prefix_count)
                .and_then(|value| usize::try_from(value).ok())
                == Some(*offset)
        }
        _ => false,
    }
}

use alloc::vec::Vec;

use super::cell_state::CellTable;
use super::cell_state_raw_access::exact_address_suffix;
use super::cell_state_raw_range_model::{InitializedRawByteRange, InitializedRawRangeUnit};
use super::cell_state_raw_range_offset::NormalizedRawOffset;
use super::i32_extent_proof::{
    copied_element_count_from_byte_count, place_covers_scaled_count, scalar_place_covers_count,
};
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, PlaceProjection};
use super::place_utils::place_with_suffix;

/// 旧領域で初期化済みの範囲と、新しい領域に収まる範囲の共通部分を求める。
/// 呼び出し前の所有者の容量が定数の場合は、その上限も適用する。
pub(super) struct RetainedPrefix<'a> {
    next: &'a Place,
    minimum: i32,
    previous: Option<i32>,
}

impl<'a> RetainedPrefix<'a> {
    pub(super) fn new(
        sizes: Option<(&'a Place, &'a Place)>,
        aliases: &RawCellAddressAliases,
    ) -> Option<Self> {
        let (old, new) = sizes?;
        let bounds = aliases.i32_bounds_with_context(new, &mut Default::default());
        let previous = aliases.i32_value(old);
        if bounds.min > bounds.max || bounds.max <= 0 || previous.is_some_and(|n| n <= 0) {
            return None;
        }
        let minimum = bounds.min.max(0).min(previous.unwrap_or(i32::MAX));
        Some(Self { next: new, minimum, previous })
    }

    pub(super) fn known_bytes(&self) -> Place {
        Place::i32_constant(self.minimum, self.next.ty)
    }

    pub(super) fn count(
        &self,
        owner: &Place,
        address: &Place,
        range: &InitializedRawByteRange,
        aliases: &RawCellAddressAliases,
    ) -> Option<Place> {
        let offset = known_range_start_offset(exact_address_suffix(range.address(), address)?)?;
        let stride = match range.unit() {
            InitializedRawRangeUnit::Bytes => 1,
            InitializedRawRangeUnit::Elements { stride } => stride,
        };
        let count = range.count();
        let bound = aliases.i32_bounds_with_context(count, &mut Default::default());
        if bound.min > bound.max || bound.max <= 0 || stride == 0 {
            return None;
        }
        let complete = |bytes: i32| {
            usize::try_from(bytes).ok()?.saturating_sub(offset).checked_div(stride)
        };
        let minimum = complete(self.minimum)?;
        let upper = usize::try_from(bound.max).ok()?;
        // 旧容量の射影を新容量に置換すると、拡張した未書き込み領域まで
        // 初期化されたと誤認する。所有者に依存しない長さだけを維持する。
        if bound.min >= 0 && aliases.i32_value(count).is_none()
            && !super::cell_state_raw_range_value::range_value_depends_on(count, owner)
            && self.previous.is_none_or(|bytes| complete(bytes).is_some_and(|n| n >= upper))
            && (minimum >= upper || self.covers(range, offset, aliases))
        {
            return Some(count.clone());
        }
        let kept = bound.min.min(i32::try_from(minimum).ok()?);
        (kept > 0).then(|| Place::i32_constant(kept, count.ty))
    }

    /// 使用量が旧容量に等しい経路では、旧容量を超える新容量は使用量も覆う。
    /// 加減算による変形を行わず、二つの比較が同じ整数を指す場合だけを扱う。
    fn covers(
        &self,
        range: &InitializedRawByteRange,
        offset: usize,
        aliases: &RawCellAddressAliases,
    ) -> bool {
        use super::model::ResourceI32RelationOp::{Eq, Ge, Gt};

        if copy_count_covers_full_range(range, offset, self.next, aliases) {
            return true;
        }
        aliases
            .i32_relation_neighbors(self.next, &mut Default::default())
            .iter()
            .any(|(op, middle)| {
                matches!(op, Ge | Gt | Eq)
                    && aliases.i32_relation_truth(self.next, Ge, middle) == Some(true)
                    && copy_count_covers_full_range(range, offset, middle, aliases)
            })
    }
}

impl CellTable {
    pub(super) fn copy_initialized_raw_byte_ranges_for_bulk_copy(
        &self,
        source: &Place,
        target: &Place,
        count: &Place,
        raw_aliases: &RawCellAddressAliases,
    ) -> Vec<InitializedRawByteRange> {
        self.initialized_raw_byte_ranges
            .iter()
            .filter_map(|range| {
                if crate::resource::cell_state_raw_range_cover::initialized_subrange(
                    range, source, count, raw_aliases,
                ) {
                    return Some(InitializedRawByteRange {
                        address: target.clone(),
                        count: raw_aliases.canonicalize_scalar(count),
                        unit: range.unit(),
                        ty: range.ty(),
                    });
                }
                let suffix = exact_address_suffix(&range.address, source)?;
                let offset = known_range_start_offset(suffix)?;
                let address = place_with_suffix(target, suffix, range.address.ty);
                initialized_range_transferred_by_bulk_copy(
                    range,
                    address,
                    offset,
                    count,
                    raw_aliases,
                )
            })
            .collect()
    }
}

fn known_range_start_offset(suffix: &[PlaceProjection]) -> Option<usize> {
    match NormalizedRawOffset::from_suffix(suffix)? {
        NormalizedRawOffset::Known(offset) => Some(offset),
        NormalizedRawOffset::Symbolic { .. } | NormalizedRawOffset::ScaledSymbolic { .. } => None,
    }
}

fn initialized_range_transferred_by_bulk_copy(
    range: &InitializedRawByteRange,
    address: Place,
    offset: usize,
    count: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> Option<InitializedRawByteRange> {
    if copy_count_covers_full_range(range, offset, count, raw_aliases) {
        return Some(InitializedRawByteRange {
            address,
            count: raw_aliases.canonicalize_scalar(range.count()),
            unit: range.unit,
            ty: range.ty,
        });
    }
    // 部分複製では、先頭の変位を差し引いた後に完全な要素だけを数える。
    // 記号長では、オフセットと積を証明できる既存の規則だけを適用する。
    if let Some(bytes) = raw_aliases.i32_value(count) {
        let available = usize::try_from(bytes).ok()?.checked_sub(offset)?;
        let stride = match range.unit {
            InitializedRawRangeUnit::Bytes => 1,
            InitializedRawRangeUnit::Elements { stride } => stride,
        };
        let complete = i32::try_from(available.checked_div(stride)?).ok()?;
        if complete == 0 {
            return None;
        }
        let retained = Place::i32_constant(complete, range.count().ty);
        if scalar_place_covers_count(raw_aliases, range.count(), &retained) {
            return Some(InitializedRawByteRange {
                address,
                count: retained,
                unit: range.unit,
                ty: range.ty,
            });
        }
    }
    if offset != 0 {
        return None;
    }
    match range.unit {
        InitializedRawRangeUnit::Bytes => {
            if scalar_place_covers_count(raw_aliases, range.count(), count) {
                Some(InitializedRawByteRange {
                    address,
                    count: raw_aliases.canonicalize_scalar(count),
                    unit: range.unit,
                    ty: range.ty,
                })
            } else {
                None
            }
        }
        InitializedRawRangeUnit::Elements { stride } => {
            let element_count = copied_element_count_from_byte_count(raw_aliases, count, stride)?;
            if scalar_place_covers_count(raw_aliases, range.count(), &element_count) {
                Some(InitializedRawByteRange {
                    address,
                    count: element_count,
                    unit: range.unit,
                    ty: range.ty,
                })
            } else {
                None
            }
        }
    }
}

fn copy_count_covers_full_range(
    range: &InitializedRawByteRange,
    offset: usize,
    count: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> bool {
    if offset == 0 {
        return place_covers_range_bytes(count, range, raw_aliases);
    }
    if let Some(range_bytes) = initialized_range_byte_count_value(range, raw_aliases) {
        let Some(required) = offset.checked_add(range_bytes) else {
            return false;
        };
        let Ok(required) = i32::try_from(required) else {
            return false;
        };
        return scalar_place_covers_count(
            raw_aliases,
            count,
            &Place::i32_constant(required, count.ty),
        );
    }
    false
}

fn place_covers_range_bytes(
    available: &Place,
    range: &InitializedRawByteRange,
    raw_aliases: &RawCellAddressAliases,
) -> bool {
    match range.unit {
        InitializedRawRangeUnit::Bytes => {
            scalar_place_covers_count(raw_aliases, available, range.count())
        }
        InitializedRawRangeUnit::Elements { stride } => {
            place_covers_scaled_count(raw_aliases, available, range.count(), stride)
        }
    }
}

fn initialized_range_byte_count_value(
    range: &InitializedRawByteRange,
    raw_aliases: &RawCellAddressAliases,
) -> Option<usize> {
    let count = usize::try_from(raw_aliases.i32_value(range.count())?).ok()?;
    match range.unit {
        InitializedRawRangeUnit::Bytes => Some(count),
        InitializedRawRangeUnit::Elements { stride } => count.checked_mul(stride),
    }
}

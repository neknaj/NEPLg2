use crate::types::TypeId;

use super::cell_state::CellTable;
use super::cell_state_raw_access::exact_address_suffix;
use super::cell_state_raw_range::InitializedRawRangeUnit;
use super::cell_state_raw_range_model::InitializedRawByteRange;
use super::initialized_alias::RawCellAddressAliases;
use super::model::Place;

impl CellTable {
    pub(super) fn raw_range_initialized_for_count(
        &self,
        address: &Place,
        count: &Place,
        ty: TypeId,
        raw_aliases: &RawCellAddressAliases,
    ) -> bool {
        // 要素数の別名は、同じ型と開始位置を持つ範囲を見つけた時点で一度だけ求める。
        let mut base = None;
        let mut requested = None;
        self.initialized_raw_byte_ranges.iter().any(|range| {
            if range.ty != ty {
                return false;
            }
            let base = base.get_or_insert_with(|| raw_aliases.canonicalize(address));
            // 集約値の移動では範囲の起点が移動先に移る。両方の経路を同じ代表に揃え、
            // フィールドと変位がすべて一致する場合だけ長さを照合する。
            let same_start = |start: &Place| {
                exact_address_suffix(base, start).is_some_and(|suffix| suffix.is_empty())
            };
            if !same_start(range.address()) && !same_start(&raw_aliases.canonicalize(range.address())) {
                return crate::resource::cell_state_raw_range_cover::initialized_subrange(
                    range, base, count, raw_aliases,
                );
            }
            let count = requested.get_or_insert_with(|| raw_aliases.canonicalize_scalar(count));
            initialized_range_count_covers(range, count, raw_aliases)
        })
    }
}

fn initialized_range_count_covers(
    range: &InitializedRawByteRange,
    requested: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> bool {
    if scalar_values_overlap(range.count(), requested, raw_aliases) {
        return range_unit_can_cover_byte_count(range.unit());
    }
    let available = raw_aliases.canonicalize_scalar(range.count());
    if available == *requested {
        return range_unit_can_cover_byte_count(range.unit());
    }
    let (Some(available), Some(requested)) = (
        raw_aliases.i32_value(&available),
        raw_aliases.i32_value(requested),
    ) else {
        return false;
    };
    let (Ok(available), Ok(requested)) = (usize::try_from(available), usize::try_from(requested))
    else {
        return false;
    };
    let available_bytes = match range.unit() {
        InitializedRawRangeUnit::Bytes => Some(available),
        InitializedRawRangeUnit::Elements { stride } => available.checked_mul(stride),
    };
    available_bytes.is_some_and(|bytes| requested <= bytes)
}

fn scalar_values_overlap(left: &Place, right: &Place, raw_aliases: &RawCellAddressAliases) -> bool {
    let left_aliases = raw_aliases.scalar_aliases_for(left);
    let right_aliases = raw_aliases.scalar_aliases_for(right);
    left_aliases
        .iter()
        .any(|left| right_aliases.iter().any(|right| left == right))
}

fn range_unit_can_cover_byte_count(unit: InitializedRawRangeUnit) -> bool {
    matches!(
        unit,
        InitializedRawRangeUnit::Bytes | InitializedRawRangeUnit::Elements { stride: 1.. }
    )
}

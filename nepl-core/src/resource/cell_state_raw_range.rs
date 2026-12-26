use alloc::vec::Vec;

use crate::layout::storage_size_bytes;
use crate::types::{TypeCtx, TypeId};

use super::cell_state::{raw_addresses_overlap, CellTable};
use super::cell_state_raw_range_cover::raw_byte_range_address_covers;
pub(super) use super::cell_state_raw_range_model::{
    InitializedRawByteRange, InitializedRawRangeUnit,
};
use super::initialized_alias::RawCellAddressAliases;
use super::model::Place;
use super::place_utils::replace_place_prefix;

/// 一つの関数要約が同時に保証する初期化範囲。文字列のデータ領域には
/// 同じアドレスと長さに対して u8 と i32 の両方の読み取り条件がある。
#[derive(Default)]
pub(super) struct ProjectedRawByteRanges(Vec<InitializedRawByteRange>);

impl ProjectedRawByteRanges {
    /// 型の異なる MemPtr では raw フィールドを選択した後に別名を解決する。
    pub(super) fn push(
        &mut self,
        address: &Place,
        count: &Place,
        unit: InitializedRawRangeUnit,
        ty: TypeId,
        raw_aliases: &RawCellAddressAliases,
    ) {
        self.0.push(InitializedRawByteRange {
            address: raw_aliases.canonicalize(address),
            // 文字列の長さを格納するセルでは値の別名に先立って参照先を解決する。
            count: raw_aliases.canonicalize_scalar(&raw_aliases.canonicalize(count)),
            unit,
            ty,
        });
    }

    /// 呼び出し前の重複範囲を全て除去してから新しい条件を反映する。
    /// 個別に置換すると同じ要約内の条件が消え、再帰呼び出しで収束しない。
    pub(super) fn apply(self, cells: &mut CellTable) {
        if self.0.is_empty() {
            return;
        }
        cells.initialized_raw_byte_ranges.retain(|old| {
            !self
                .0
                .iter()
                .any(|new| raw_addresses_overlap(&old.address, &new.address))
        });
        cells.extend_initialized_raw_byte_ranges(self.0);
    }
}

impl CellTable {
    pub(super) fn initialized_raw_byte_ranges(&self) -> &[InitializedRawByteRange] {
        &self.initialized_raw_byte_ranges
    }

    pub(super) fn raw_cell_initialized_by_byte_range(
        &self,
        address: &Place,
        ty: TypeId,
        raw_aliases: &RawCellAddressAliases,
        types: &TypeCtx,
    ) -> bool {
        let access_size_bytes = storage_size_bytes(types, ty);
        self.initialized_raw_byte_ranges.iter().any(|range| {
            range.ty == ty
                && raw_byte_range_address_covers(range, address, raw_aliases, access_size_bytes)
        })
    }

    pub(super) fn mark_initialized_raw_byte_range(
        &mut self,
        address: &Place,
        count: &Place,
        unit: InitializedRawRangeUnit,
        ty: TypeId,
    ) {
        self.clear_initialized_raw_byte_ranges_under(address);
        self.add_initialized_raw_byte_range(address, count, unit, ty);
    }

    pub(super) fn add_initialized_raw_byte_range(
        &mut self,
        address: &Place,
        count: &Place,
        unit: InitializedRawRangeUnit,
        ty: TypeId,
    ) {
        let range = InitializedRawByteRange {
            address: address.clone(),
            count: count.clone(),
            unit,
            ty,
        };
        if !self
            .initialized_raw_byte_ranges
            .iter()
            .any(|existing| existing == &range)
        {
            self.initialized_raw_byte_ranges.push(range);
        }
    }

    pub(super) fn clear_initialized_raw_byte_ranges_under(&mut self, address: &Place) {
        self.initialized_raw_byte_ranges
            .retain(|range| !raw_addresses_overlap(&range.address, address));
    }

    pub(super) fn extend_initialized_raw_byte_ranges(
        &mut self,
        ranges: Vec<InitializedRawByteRange>,
    ) {
        for range in ranges {
            if !self.initialized_raw_byte_ranges.contains(&range) {
                self.initialized_raw_byte_ranges.push(range);
            }
        }
    }
}

pub(super) fn rekey_initialized_raw_byte_ranges(
    ranges: &mut Vec<InitializedRawByteRange>,
    source: &Place,
    target: &Place,
) {
    for range in ranges {
        if let Some(address) = replace_place_prefix(&range.address, source, target) {
            range.address = address;
        }
        if let Some(count) = replace_place_prefix(&range.count, source, target) {
            range.count = count;
        }
    }
}

pub(super) fn merge_initialized_raw_byte_range_refs(
    paths: &[&CellTable],
) -> Vec<InitializedRawByteRange> {
    let Some((first, rest)) = paths.split_first() else {
        return Vec::new();
    };
    first
        .initialized_raw_byte_ranges
        .iter()
        .filter(|range| {
            rest.iter()
                .all(|path| path.initialized_raw_byte_ranges.contains(range))
        })
        .cloned()
        .collect()
}

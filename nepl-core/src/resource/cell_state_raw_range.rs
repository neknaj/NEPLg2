use alloc::vec::Vec;

use crate::layout::storage_size_bytes;
use crate::types::{TypeCtx, TypeId};

use super::cell_state::{raw_addresses_overlap, CellTable};
use super::cell_state_raw_range_cover::raw_byte_range_address_covers;
pub(super) use super::cell_state_raw_range_model::{
    InitializedRawByteRange, InitializedRawRangeUnit,
};
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, PlaceProjection};
use super::place_utils::replace_place_prefix;

/// 一つの関数要約が同時に保証する初期化範囲。文字列のデータ領域には
/// 同じアドレスと長さに対して u8 と i32 の両方の読み取り条件がある。
#[derive(Default)]
pub(super) struct ProjectedRawByteRanges(Vec<InitializedRawByteRange>);

impl RawCellAddressAliases {
    /// セルから得た長さは格納先のアドレスを先に解決する。値の由来を表す
    /// 射影は、同じ数値であることが確定した場合にだけ整数の別名に含める。
    pub(super) fn canonicalize_range_count(&self, count: &Place) -> Place {
        if count.projections.contains(&PlaceProjection::Deref) {
            self.canonicalize_scalar(&self.canonicalize_cell(count))
        } else {
            self.canonicalize_scalar(count)
        }
    }
}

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
            count: raw_aliases.canonicalize_range_count(count),
            unit,
            ty,
        });
    }

    /// 呼び出し前の重複範囲を全て除去してから新しい条件を反映する。
    /// 個別に置換すると同じ要約内の条件が消え、再帰呼び出しで収束しない。
    pub(super) fn apply(self, cells: &mut CellTable) {
        self.replace(cells, None);
    }

    pub(super) fn apply_counted(
        self,
        cells: &mut CellTable,
        aliases: &RawCellAddressAliases,
    ) {
        self.replace(cells, Some(aliases));
    }

    fn replace(self, cells: &mut CellTable, appending: Option<&RawCellAddressAliases>) {
        if self.0.is_empty() {
            return;
        }
        cells.initialized_raw_byte_ranges.retain(|old| {
            self.0.iter().all(|new| {
                !raw_addresses_overlap(&old.address, &new.address)
                    || appending.is_some_and(|aliases| old.ends_at_start_of(new, aliases))
            })
        });
        cells.extend_initialized_raw_byte_ranges(self.0);
    }
}

impl CellTable {
    /// 変位を伴う格納では、格納先のセルとそのバイト範囲が同時に初期化される。
    /// 追記の検査には型、先頭、変位、要素幅のすべてを引き継ぐ。
    pub(super) fn mark_initialized_param_cell(&mut self, types: &TypeCtx, cell: &Place) {
        use super::cell_state_raw_access::address_is_identifiable;
        use super::model::ResourceOffset;

        self.mark_initialized(cell);
        let [.., PlaceProjection::StorageOffset(ResourceOffset::Symbolic { .. }), PlaceProjection::Deref] =
            cell.projections.as_slice()
        else {
            return;
        };
        if !address_is_identifiable(cell) || !types.is_copy(cell.ty) {
            return;
        }
        let Ok(width) = i32::try_from(storage_size_bytes(types, cell.ty)) else {
            return;
        };
        if width == 0 {
            return;
        }
        let mut address = cell.clone();
        address.projections.pop();
        address.ty = types.i32();
        self.add_initialized_raw_byte_range(
            &address,
            &Place::i32_constant(width, types.i32()),
            InitializedRawRangeUnit::Bytes,
            cell.ty,
        );
    }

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
        if self.initialized_raw_byte_ranges.is_empty() {
            return false;
        }
        let access_size_bytes = storage_size_bytes(types, ty);
        let covered = |address: &Place| {
            self.initialized_raw_byte_ranges.iter().any(|range| {
                range.ty == ty
                    && raw_byte_range_address_covers(range, address, raw_aliases, access_size_bytes)
            })
        };
        if covered(address) {
            return true;
        }
        // 変位を含む別名の代表が中間の局所変数を基底とする場合がある。
        // 末尾の変位列を保ったまま基底だけを解決し、同じ幅の読み出しを照合する。
        let prefix = address
            .projections
            .iter()
            .rposition(|step| !matches!(step, PlaceProjection::StorageOffset(_)))
            .map_or(0, |index| index + 1);
        let offsets = &address.projections[prefix..];
        if offsets.is_empty() {
            return false;
        }
        let mut base = address.clone();
        base.projections.truncate(prefix);
        let mut resolved = raw_aliases.canonicalize(&base);
        if resolved == base {
            return false;
        }
        resolved.projections.extend_from_slice(offsets);
        covered(&resolved)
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

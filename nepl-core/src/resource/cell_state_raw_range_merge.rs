extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use super::cell_state::CellTable;
use super::cell_state_raw_range::{merge_initialized_raw_byte_range_refs, InitializedRawByteRange};
use super::initialized_alias::RawCellAddressAliases;
use super::model::Place;

/// 各経路で初期化を確認できる範囲だけを残す。経路ごとに長さやアドレスの
/// 別名が異なるため、どの経路の範囲も共通部分の候補になり得る。
pub(super) fn merge_initialized_raw_byte_range_refs_with_raw_aliases(
    paths: &[&CellTable],
    raw_alias_paths: &[&RawCellAddressAliases],
    merged_raw_aliases: &RawCellAddressAliases,
) -> Vec<InitializedRawByteRange> {
    if paths.len() != raw_alias_paths.len() {
        return merge_initialized_raw_byte_range_refs(paths);
    }
    if paths.is_empty()
        || paths
            .iter()
            .any(|path| path.initialized_raw_byte_ranges.is_empty())
    {
        return Vec::new();
    }

    let mut indexes = Vec::with_capacity(paths.len());
    let mut merged = RangeAliases::new(merged_raw_aliases);
    let mut candidates = Vec::new();
    let mut seen = BTreeSet::new();
    for (path, aliases) in paths.iter().zip(raw_alias_paths) {
        let mut index = RangeIndex::new(aliases);
        for range in path.initialized_raw_byte_ranges() {
            let normalized = index.insert(range);
            // 統合後の別名は候補の列挙に使う。各候補の根拠は統合前の経路で検査する。
            for candidate in [range.clone(), normalized, merged.normalize(range)] {
                if seen.insert(candidate.clone()) {
                    candidates.push(candidate);
                }
            }
        }
        indexes.push(index);
    }
    candidates.retain(|range| indexes.iter_mut().all(|index| index.covers(range)));
    candidates
}

/// アドレスと長さでは別名の解決規則が異なる。正規化の結果は同じ経路内で共有する。
struct RangeAliases<'a> {
    aliases: &'a RawCellAddressAliases,
    addresses: BTreeMap<Place, Place>,
    counts: BTreeMap<Place, Place>,
}

impl<'a> RangeAliases<'a> {
    fn new(aliases: &'a RawCellAddressAliases) -> Self {
        Self {
            aliases,
            addresses: BTreeMap::new(),
            counts: BTreeMap::new(),
        }
    }

    fn normalize(&mut self, range: &InitializedRawByteRange) -> InitializedRawByteRange {
        let address = self
            .addresses
            .entry(range.address.clone())
            .or_insert_with(|| self.aliases.canonicalize(range.address()));
        let count = self
            .counts
            .entry(range.count.clone())
            .or_insert_with(|| self.aliases.canonicalize_scalar(range.count()));
        InitializedRawByteRange {
            address: address.clone(),
            count: count.clone(),
            unit: range.unit,
            ty: range.ty,
        }
    }
}

struct RangeIndex<'a> {
    normalization: RangeAliases<'a>,
    ranges: BTreeMap<Place, Vec<InitializedRawByteRange>>,
    lengths: BTreeMap<Place, Option<i32>>,
}

impl<'a> RangeIndex<'a> {
    fn new(aliases: &'a RawCellAddressAliases) -> Self {
        Self {
            normalization: RangeAliases::new(aliases),
            ranges: BTreeMap::new(),
            lengths: BTreeMap::new(),
        }
    }

    fn insert(&mut self, range: &InitializedRawByteRange) -> InitializedRawByteRange {
        let normalized = self.normalization.normalize(range);
        self.ranges
            .entry(normalized.address.clone())
            .or_default()
            .push(normalized.clone());
        normalized
    }

    fn covers(&mut self, expected: &InitializedRawByteRange) -> bool {
        let expected = self.normalization.normalize(expected);
        let Some(ranges) = self.ranges.get(&expected.address) else {
            return false;
        };
        let mut length = |place: &Place| {
            *self
                .lengths
                .entry(place.clone())
                .or_insert_with(|| self.normalization.aliases.i32_value(place))
        };
        ranges.iter().any(|range| {
            if range.ty != expected.ty || range.unit != expected.unit {
                return false;
            }
            if range.count == expected.count {
                return true;
            }
            matches!((length(&range.count), length(&expected.count)),
                (Some(available), Some(requested)) if 0 <= requested && requested <= available)
        })
    }
}

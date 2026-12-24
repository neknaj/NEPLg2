extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use super::cell_state::CellTable;
use super::cell_state_raw_range_model::InitializedRawByteRange;
use super::cell_state_raw_range_value::replace_raw_range_count_value_prefix;
use super::initialized_alias::RawCellAddressAliases;
use super::model::Place;
use super::place_utils::{place_suffix_after_prefix, place_with_suffix, replace_place_prefix};

impl CellTable {
    pub(super) fn copy_initialized_raw_byte_ranges_through_value_aliases(
        &mut self,
        source: &Place,
        target: &Place,
        raw_aliases: &RawCellAddressAliases,
    ) {
        if self.initialized_raw_byte_ranges.is_empty() {
            return;
        }
        self.copy_initialized_raw_byte_ranges_through_value(source, target);
        let source_address_canonical = raw_aliases.canonicalize(source);
        let mut source_aliases = None;
        let mut count_aliases = BTreeMap::new();
        let mut copied = Vec::new();
        for range in &self.initialized_raw_byte_ranges {
            let address = replace_place_prefix(&range.address, source, target).or_else(|| {
                let canonical = raw_aliases.canonicalize(&range.address);
                let suffix = place_suffix_after_prefix(&canonical, &source_address_canonical)?;
                Some(place_with_suffix(target, &suffix, range.address.ty))
            });
            let count =
                replace_raw_range_count_value_prefix(&range.count, source, target).or_else(|| {
                    if range.count.ty != source.ty || source.ty != target.ty {
                        return None;
                    }
                    // 同じ長さを参照する範囲が複数ある。コピー中は別名が変化しないため、
                    // 同一の値を指すかどうかは長さごとに一度だけ調べる。
                    let same = count_aliases.entry(&range.count).or_insert_with(|| {
                        let sources = source_aliases
                            .get_or_insert_with(|| raw_aliases.scalar_aliases_for_value(source));
                        raw_aliases
                            .scalar_aliases_for_value(&range.count)
                            .iter()
                            .any(|alias| sources.contains(alias))
                    });
                    same.then(|| target.clone())
                });
            if address.is_none() && count.is_none() {
                continue;
            }
            copied.push(InitializedRawByteRange {
                address: address.unwrap_or_else(|| range.address.clone()),
                count: count.unwrap_or_else(|| range.count.clone()),
                unit: range.unit,
                ty: range.ty,
            });
        }
        self.extend_initialized_raw_byte_ranges(copied);
    }
}

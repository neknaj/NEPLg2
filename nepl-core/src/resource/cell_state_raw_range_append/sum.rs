//! 隣接する二つの初期化範囲に対し、長さの和を指す値が生成された時点で
//! 先頭からの保証を記録する。長さの代入時には通常の値の転送規則を用いる。
use alloc::vec::Vec;

use super::{CellTable, I32ValueCondition, InitializedRawByteRange, InitializedRawRangeUnit};
use crate::resource::initialized_alias::RawCellAddressAliases;
use crate::resource::model::{Place, PlaceProjection, PlaceRoot, ResourceI32RelationOp, ResourceOffset};

impl CellTable {
    pub(in crate::resource) fn record_initialized_byte_sum(
        &mut self,
        aliases: &mut RawCellAddressAliases,
        output: &Place,
        left: &Place,
        right: &Place,
    ) {
        // 変位付きの書き込みがなければ、整数の別名を調べる必要はない。
        // 一方の加数が 0 の場合は、通常の整数値の転送で元の長さを参照できる。
        if self.initialized_raw_byte_ranges.len() < 2
            || !self.initialized_raw_byte_ranges.iter().any(|range| {
                range.unit == InitializedRawRangeUnit::Bytes
                    && matches!(range.address.projections.last(), Some(
                        PlaceProjection::StorageOffset(
                            ResourceOffset::Known(_) | ResourceOffset::Symbolic { .. }
                        )
                    ))
            })
        {
            return;
        }
        let mut context = Default::default();
        let left = aliases.canonicalize_scalar_with_context(left, &mut context);
        let right = aliases.canonicalize_scalar_with_context(right, &mut context);
        let mut first = Vec::new();
        let mut second = Vec::new();
        for range in &self.initialized_raw_byte_ranges {
            if range.unit != InitializedRawRangeUnit::Bytes {
                continue;
            }
            let count = aliases.canonicalize_scalar_with_context(range.count(), &mut context);
            // 単一の格納は要素幅を定数で持つ。呼び出し側の加数は一時変数でもよい。
            let mut matches = |addend: &Place| {
                count == *addend || matches!(count.root, PlaceRoot::I32Constant(width)
                    if aliases.i32_value_with_context(addend, &mut context) == Some(width))
            };
            if matches(&left) {
                first.push(range);
            }
            if matches(&right) {
                second.push(range);
            }
        }
        if first.is_empty() || second.is_empty() {
            return;
        }

        // 加算の順序はメモリ上の並びを決めない。二つの範囲の型と境界を照合する。
        let mut composed = Vec::new();
        for (heads, tails) in [(&first, &second), (&second, &first)] {
            for head in heads {
                if tails.iter().any(|tail| {
                    head.ty == tail.ty && head.ends_at_start_of(tail, aliases)
                }) {
                    composed.push(InitializedRawByteRange {
                        address: head.address.clone(),
                        count: output.clone(),
                        unit: InitializedRawRangeUnit::Bytes,
                        ty: head.ty,
                    });
                }
            }
            if left == right {
                break;
            }
        }
        if composed.is_empty() || !sum_fits(aliases, &left, &right) {
            return;
        }
        aliases.add_i32_condition(output, I32ValueCondition::NonNegative);
        self.extend_initialized_raw_byte_ranges(composed);
    }
}

/// 加算前の上限が不明な場合、追加バイト数が残容量以下であることを検査する。
/// 非負の i32 同士の減算は桁あふれを起こさない。
fn sum_fits(aliases: &RawCellAddressAliases, left: &Place, right: &Place) -> bool {
    let mut context = Default::default();
    let a = aliases.i32_bounds_with_context(left, &mut context);
    let b = aliases.i32_bounds_with_context(right, &mut context);
    if a.min < 0 || b.min < 0 || a.min > a.max || b.min > b.max {
        return false;
    }
    if a.max.checked_add(b.max).is_some() {
        return true;
    }
    for (prefix, appended) in [(left, right), (right, left)] {
        for (op, limit) in aliases.i32_relation_neighbors(appended, &mut context).iter() {
            if !matches!(op, ResourceI32RelationOp::Lt | ResourceI32RelationOp::Le
                | ResourceI32RelationOp::Eq)
            {
                continue;
            }
            for (capacity, used) in aliases.i32_difference_sources(limit) {
                if used == *prefix
                    && aliases.i32_condition_is_known_true_with_context(
                        &capacity, I32ValueCondition::NonNegative, &mut context,
                    )
                {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests;

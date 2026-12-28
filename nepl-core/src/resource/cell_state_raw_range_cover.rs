extern crate alloc;

use super::cell_state_raw_access::{
    address_is_identifiable, exact_address_suffix, has_symbolic_offset, position,
};
use super::cell_state_raw_range_model::{InitializedRawByteRange, InitializedRawRangeUnit};
use super::cell_state_raw_range_offset::NormalizedRawOffset;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{I32ValueCondition, Place, ResourceI32RelationOp};
use super::raw_cell_value_flow_alias::raw_cell_place_with_canonical_symbolic_offsets;
use crate::types::{TypeCtx, TypeId};

impl InitializedRawByteRange {
    /// 転送元に必要な要素の型と個数を照合する。先頭が一致する場合は個数を
    /// 直接比較し、開始位置が異なる場合は両端の位置を検査する。
    pub(super) fn covers_typed_source(
        &self,
        types: &TypeCtx,
        aliases: &RawCellAddressAliases,
        source: &Place,
        count: &Place,
        element: TypeId,
        stride: usize,
    ) -> bool {
        let width = match self.unit() {
            InitializedRawRangeUnit::Bytes => 1,
            InitializedRawRangeUnit::Elements { stride } => stride,
        };
        stride > 0 && width == stride && types.same_type(self.ty(), element)
            && ((exact_address_suffix(self.address(), source).is_some_and(|s| s.is_empty())
                && super::i32_extent_proof::scalar_place_covers_count(aliases, self.count(), count))
                || initialized_subrange(self, source, count, aliases))
    }
}

/// 初期化済み区間の途中から `end - start` バイトを転送する場合を扱う。
/// 変位と減数の一致を確認し、両端の大小を減算の前に検査する。
pub(super) fn initialized_subrange(
    range: &InitializedRawByteRange,
    source: &Place,
    count: &Place,
    aliases: &RawCellAddressAliases,
) -> bool {
    if source.root != range.address().root
        || !matches!(range.unit(), InitializedRawRangeUnit::Bytes
            | InitializedRawRangeUnit::Elements { stride: 1 })
        || aliases.i32_differences.facts.is_empty()
    {
        return false;
    }
    let Some(offset) = relative_byte_offset(source, range.address()) else {
        return false;
    };
    let start = match offset {
        NormalizedRawOffset::Symbolic { place, known: 0 } => aliases.canonicalize_scalar(&place),
        NormalizedRawOffset::Known(n) if n > 0 => {
            let Ok(n) = i32::try_from(n) else { return false };
            Place::i32_constant(n, count.ty)
        }
        _ => return false,
    };
    if !aliases.i32_condition_is_known_true(&start, I32ValueCondition::NonNegative) {
        return false;
    }
    aliases.i32_difference_sources(count).into_iter().any(|(end, sub)| {
        (sub == start || aliases.i32_value(&start).is_some_and(|n| aliases.i32_value(&sub) == Some(n)))
            && super::i32_extent_proof::scalar_place_covers_count(aliases, &end, &start)
            && super::i32_extent_proof::scalar_place_covers_count(aliases, range.count(), &end)
    })
}

pub(super) fn raw_byte_range_address_covers(
    range: &InitializedRawByteRange,
    address: &Place,
    raw_aliases: &RawCellAddressAliases,
    access_size_bytes: usize,
) -> bool {
    let start = range.address();
    if address.root != start.root {
        return false;
    }
    let Some(offset) = relative_byte_offset(address, start).or_else(|| {
        if !has_symbolic_offset(start) && !has_symbolic_offset(address) {
            return None;
        }
        let address = raw_cell_place_with_canonical_symbolic_offsets(address, raw_aliases);
        let start = raw_cell_place_with_canonical_symbolic_offsets(start, raw_aliases);
        relative_byte_offset(&address, &start)
    }) else {
        return false;
    };
    offset_is_in_initialized_range(offset, range, raw_aliases, access_size_bytes)
}

/// 初期化の証明には開始位置の一致が必要である。競合検出で使う
/// 「重なる可能性がある」という条件では別の記号変位も一致してしまう。
fn relative_byte_offset(address: &Place, start: &Place) -> Option<NormalizedRawOffset> {
    if let Some(suffix) = exact_address_suffix(address, start) {
        return NormalizedRawOffset::from_suffix(suffix);
    }
    // 同じ基底に異なる定数変位が付く場合は、差が非負のときだけ使う。
    if address.root != start.root || !address_is_identifiable(start) {
        return None;
    }
    let (a_base, a) = position(&address.projections)?;
    let (s_base, s) = position(&start.projections)?;
    if a_base != s_base {
        return None;
    }
    Some(NormalizedRawOffset::Known(a.checked_sub(s)?))
}

fn offset_is_in_initialized_range(
    offset: NormalizedRawOffset,
    range: &InitializedRawByteRange,
    raw_aliases: &RawCellAddressAliases,
    access_size_bytes: usize,
) -> bool {
    match offset {
        NormalizedRawOffset::Known(offset) => {
            known_offset_is_in_initialized_range(offset, range, raw_aliases, access_size_bytes)
        }
        NormalizedRawOffset::Symbolic { place, known } => symbolic_offset_is_in_initialized_range(
            &place,
            known,
            range,
            raw_aliases,
            access_size_bytes,
        ),
        NormalizedRawOffset::ScaledSymbolic {
            place,
            scale,
            known,
        } => scaled_symbolic_offset_is_in_initialized_range(
            &place,
            scale,
            known,
            range,
            raw_aliases,
            access_size_bytes,
        ),
    }
}

fn known_offset_is_in_initialized_range(
    offset: usize,
    range: &InitializedRawByteRange,
    raw_aliases: &RawCellAddressAliases,
    access_size_bytes: usize,
) -> bool {
    let count = if let Some(count) = raw_aliases.i32_value(range.count()) {
        count
    } else {
        // 長さが実行時に決まる場合、全経路で保証される最小の長さまで読める。
        // 変位とアクセス幅の加算は対象の整数幅に収まる場合だけ行う。
        let bounds = raw_aliases.i32_bounds_with_context(range.count(), &mut Default::default());
        if bounds.min > bounds.max {
            return false;
        }
        bounds.min
    };
    let Ok(count) = usize::try_from(count) else {
        return false;
    };
    let Some(end) = offset.checked_add(access_size_bytes) else {
        return false;
    };
    match range.unit() {
        InitializedRawRangeUnit::Bytes => end <= count,
        InitializedRawRangeUnit::Elements { stride } => {
            stride > 0
                && offset % stride == 0
                && access_size_bytes <= stride
                && offset / stride < count
        }
    }
}

fn symbolic_offset_is_in_initialized_range(
    place: &Place,
    known: usize,
    range: &InitializedRawByteRange,
    raw_aliases: &RawCellAddressAliases,
    access_size_bytes: usize,
) -> bool {
    match range.unit() {
        InitializedRawRangeUnit::Bytes => {
            symbolic_offset_is_in_byte_range(place, known, range, raw_aliases, access_size_bytes)
        }
        InitializedRawRangeUnit::Elements { .. } if known == 0 => {
            let Some((source, scale)) = raw_aliases.i32_scaled_source(place) else {
                return false;
            };
            scaled_symbolic_offset_is_in_initialized_range(
                &source,
                scale,
                known,
                range,
                raw_aliases,
                access_size_bytes,
            )
        }
        InitializedRawRangeUnit::Elements { .. } => false,
    }
}

fn symbolic_offset_is_in_byte_range(
    place: &Place,
    known: usize,
    range: &InitializedRawByteRange,
    raw_aliases: &RawCellAddressAliases,
    access_size_bytes: usize,
) -> bool {
    raw_aliases.i32_condition_truth(place, I32ValueCondition::NonNegative) == Some(true)
        && symbolic_offset_end_is_in_byte_range(
            place,
            known,
            access_size_bytes,
            range.count(),
            raw_aliases,
        )
}

fn scaled_symbolic_offset_is_in_initialized_range(
    place: &Place,
    scale: usize,
    known: usize,
    range: &InitializedRawByteRange,
    raw_aliases: &RawCellAddressAliases,
    access_size_bytes: usize,
) -> bool {
    let InitializedRawRangeUnit::Elements { stride } = range.unit() else {
        return false;
    };
    known == 0
        && scale == stride
        && access_size_bytes <= stride
        && raw_aliases.i32_condition_truth(place, I32ValueCondition::NonNegative) == Some(true)
        && raw_aliases.i32_relation_truth(place, ResourceI32RelationOp::Lt, range.count())
            == Some(true)
}

fn symbolic_offset_end_is_in_byte_range(
    place: &Place,
    known: usize,
    access_size_bytes: usize,
    count: &Place,
    raw_aliases: &RawCellAddressAliases,
) -> bool {
    let Some(end_offset) = known.checked_add(access_size_bytes) else {
        return false;
    };
    if end_offset == 1
        && raw_aliases.i32_relation_truth(place, ResourceI32RelationOp::Lt, count) == Some(true)
    {
        return true;
    }
    if remaining_bytes_cover_access(place, count, end_offset, raw_aliases) {
        return true;
    }
    let Ok(required_end) = i64::try_from(end_offset) else {
        return false;
    };
    raw_aliases
        .i32_offset_targets(place)
        .into_iter()
        .any(|(target, offset)| {
            offset >= required_end
                && (raw_aliases.i32_relation_truth(&target, ResourceI32RelationOp::Le, count)
                    == Some(true)
                    || raw_aliases.i32_relation_truth(&target, ResourceI32RelationOp::Lt, count)
                        == Some(true)
                    || raw_aliases.i32_relation_truth(&target, ResourceI32RelationOp::Eq, count)
                        == Some(true))
                && offset_addition_fits(place, &target, offset, raw_aliases)
        })
}

/// 位置と加算量はともに非負の i32 である。桁あふれがあれば符号ビットが立つため、
/// 加算前の上限か、加算後の非負性を証明できるときだけ終端の比較を使用する。
fn offset_addition_fits(
    position: &Place,
    end: &Place,
    offset: i64,
    aliases: &RawCellAddressAliases,
) -> bool {
    let Ok(offset) = i32::try_from(offset) else {
        return false;
    };
    let mut context = Default::default();
    let bounds = aliases.i32_bounds_with_context(position, &mut context);
    offset >= 0
        && bounds.min <= bounds.max
        && (bounds.max.checked_add(offset).is_some()
            || aliases.i32_condition_is_known_true_with_context(
                end,
                I32ValueCondition::NonNegative,
                &mut context,
            ))
}

/// 読み出しの終端を加算する代わりに、初期化済みの残量の下限と比較する。
/// 呼出側で位置の非負性を確認済みである。長さも非負なら二つの i32 の差は
/// 必ず i32 に収まる。減算後の符号だけを根拠にすると負の長さからの桁あふれを見逃す。
fn remaining_bytes_cover_access(
    position: &Place,
    count: &Place,
    required: usize,
    aliases: &RawCellAddressAliases,
) -> bool {
    let Ok(required) = i32::try_from(required) else {
        return false;
    };
    if aliases.i32_differences.facts.is_empty() {
        return false;
    }
    let mut context = Default::default();
    if !aliases.i32_condition_is_known_true_with_context(
        count,
        I32ValueCondition::NonNegative,
        &mut context,
    ) {
        return false;
    }
    let counts = aliases.scalar_aliases_for_value_with_context(count, &mut context);
    let positions = aliases.scalar_aliases_for_value_with_context(position, &mut context);
    let covered = aliases.i32_differences.results_for(&counts, &positions).any(|difference| {
        let bounds = aliases.i32_bounds_with_context(difference, &mut context);
        bounds.min <= bounds.max && bounds.min >= required
    });
    covered
}

#[cfg(test)]
mod range_start_tests {
    use super::*;
    use crate::resource::model::{PlaceProjection, ResourceOffset};
    use crate::types::TypeCtx;
    use alloc::boxed::Box;

    #[test]
    fn the_start_requires_the_same_displacement_even_if_addresses_can_overlap() {
        let ty = TypeCtx::new().i32();
        let data = Place::local("data".into(), ty);
        let symbol = |name: &str| ResourceOffset::Symbolic {
            place: Box::new(Place::local(name.into(), ty)),
        };
        let at = |base: &Place, displacement| {
            base.clone().with_projection(PlaceProjection::StorageOffset(displacement), ty)
        };
        let start = at(&data, symbol("begin"));
        let other = at(&data, symbol("other"));
        let unknown = at(&data, ResourceOffset::Unknown);
        let word = at(&data, ResourceOffset::Known(4));
        assert_eq!(relative_byte_offset(&data, &start), None);
        assert_eq!(relative_byte_offset(&other, &start), None);
        assert_eq!(relative_byte_offset(&word, &start), None);
        assert_eq!(relative_byte_offset(&start, &word), None);
        assert_eq!(relative_byte_offset(&word, &unknown), None);
        assert_eq!(relative_byte_offset(&unknown, &unknown), None);
        let same = at(&at(&data, ResourceOffset::Known(0)), symbol("begin"));
        assert_eq!(
            relative_byte_offset(&at(&same, ResourceOffset::Known(3)), &start),
            Some(NormalizedRawOffset::Known(3))
        );
        assert_eq!(
            relative_byte_offset(&at(&data, ResourceOffset::Known(9)), &word),
            Some(NormalizedRawOffset::Known(5))
        );
    }
}

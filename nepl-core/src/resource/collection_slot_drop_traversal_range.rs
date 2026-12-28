extern crate alloc;

use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId};

use super::cell_state_raw_range_offset::NormalizedRawOffset;
use super::collection_slot_drop_traversal_known_range::{
    known_slot_offset_is_definitely_outside_initialized_count,
    known_slot_offset_is_inside_initialized_count,
};
use super::collection_slot_drop_traversal_symbolic_range::symbolic_slot_offset_is_inside_initialized_count;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, PlaceProjection, ResourceI32RelationOp, ResourceOffset};
use super::place_utils::place_suffix_after_prefix;

pub(super) fn collection_slot_offset_is_inside_initialized_count(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    slot: &Place,
    storage: &Place,
    initialized_count: &Place,
    expected_ty: TypeId,
) -> bool {
    let Some(suffix) = collection_slot_offset_suffix(slot, storage) else {
        return false;
    };
    if let Some(inside) = shifted_index_is_inside(
        types, raw_aliases, &suffix, initialized_count, expected_ty,
    ) {
        return inside;
    }
    let Some(offset) = NormalizedRawOffset::from_suffix(&suffix) else {
        return false;
    };
    match offset {
        NormalizedRawOffset::Known(offset) => known_slot_offset_is_inside_initialized_count(
            types,
            raw_aliases,
            offset,
            initialized_count,
            expected_ty,
        ),
        NormalizedRawOffset::Symbolic { place, known } => {
            symbolic_slot_offset_is_inside_initialized_count(
                types,
                raw_aliases,
                &place,
                1,
                known,
                initialized_count,
                expected_ty,
            )
        }
        NormalizedRawOffset::ScaledSymbolic {
            place,
            scale,
            known,
        } => symbolic_slot_offset_is_inside_initialized_count(
            types,
            raw_aliases,
            &place,
            scale,
            known,
            initialized_count,
            expected_ty,
        ),
    }
}

pub(super) fn collection_slot_offset_is_definitely_outside_initialized_count(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    slot: &Place,
    storage: &Place,
    initialized_count: &Place,
    expected_ty: TypeId,
) -> bool {
    let Some(suffix) = collection_slot_offset_suffix(slot, storage) else {
        return true;
    };
    // 負の差分はバイト単位の非負の変位に変換できなくても、領域内を指し得る。
    if matches!(suffix.as_slice(), [PlaceProjection::StorageOffset(
        ResourceOffset::Offset { .. } | ResourceOffset::ScaledOffset { .. }
    )]) {
        return false;
    }
    let Some(offset) = NormalizedRawOffset::from_suffix(&suffix) else {
        return true;
    };
    match offset {
        NormalizedRawOffset::Known(offset) => {
            known_slot_offset_is_definitely_outside_initialized_count(
                types,
                raw_aliases,
                offset,
                initialized_count,
                expected_ty,
            )
        }
        NormalizedRawOffset::Symbolic { .. } | NormalizedRawOffset::ScaledSymbolic { .. } => false,
    }
}

/// 添字の差分に符号がある場合、バイト数への変換前に要素数との差を求める。
/// 添字が count - d なら、d > 0 かつ count > d - 1 のときだけ範囲内である。
fn shifted_index_is_inside(
    types: &TypeCtx,
    aliases: &RawCellAddressAliases,
    suffix: &[PlaceProjection],
    count: &Place,
    expected_ty: TypeId,
) -> Option<bool> {
    let (base, shift, scale) = match suffix {
        [PlaceProjection::StorageOffset(ResourceOffset::Offset { place, offset })] => {
            (place, *offset, 1)
        }
        [PlaceProjection::StorageOffset(ResourceOffset::ScaledOffset { place, scale, offset })] => {
            (place, *offset, *scale)
        }
        _ => return None,
    };
    if scale == 0 || scale != crate::layout::storage_size_bytes(types, expected_ty) {
        return Some(false);
    }
    let base = aliases.canonicalize_scalar(base);
    let mut delta = None;
    for (source, difference) in aliases.i32_offset_reachable_from(count) {
        if source != base {
            continue;
        }
        if delta.is_some_and(|value| value != difference) {
            return Some(false);
        }
        delta = Some(difference);
    }
    let Some(limit) = delta.and_then(|d| d.checked_add(shift))
        .and_then(i64::checked_neg)
        .and_then(|distance| i32::try_from(distance).ok())
        .filter(|distance| *distance > 0)
    else {
        return Some(false);
    };
    let lower = Place::i32_constant(limit - 1, count.ty);
    Some(aliases.i32_relation_truth(&lower, ResourceI32RelationOp::Lt, count) == Some(true))
}

fn collection_slot_offset_suffix(slot: &Place, storage: &Place) -> Option<Vec<PlaceProjection>> {
    let mut suffix = place_suffix_after_prefix(slot, storage)?;
    match suffix.last() {
        Some(PlaceProjection::Deref) => {
            suffix.pop();
            Some(suffix)
        }
        _ => Some(suffix),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::model::I32ValueCondition;
    use alloc::boxed::Box;
    use alloc::string::String;

    #[test]
    fn shifted_tail_is_inside_only_after_proving_the_length_and_stride() {
        let types = TypeCtx::new();
        let ty = types.i32();
        let storage = Place::local(String::from("storage"), ty);
        let old = Place::local(String::from("old"), ty);
        let shortened = Place::local(String::from("shortened"), ty);
        let count = Place::local(String::from("count"), ty);
        let slot = |offset, scale| {
            storage.clone().with_projection(
                PlaceProjection::StorageOffset(ResourceOffset::ScaledOffset {
                    place: Box::new(old.clone()), offset, scale,
                }), ty,
            ).with_projection(PlaceProjection::Deref, ty)
        };
        let inside = |aliases: &RawCellAddressAliases, offset, scale| {
            collection_slot_offset_is_inside_initialized_count(
                &types, aliases, &slot(offset, scale), &storage, &count, ty,
            )
        };
        let mut aliases = RawCellAddressAliases::default();
        aliases.add_i32_offset(&old, &shortened, -1);
        aliases.add_i32_offset(&shortened, &count, 1);
        assert!(!inside(&aliases, -1, 4));
        assert!(!collection_slot_offset_is_definitely_outside_initialized_count(
            &types, &aliases, &slot(-1, 4), &storage, &count, ty,
        ));
        aliases.add_i32_condition(&count, I32ValueCondition::Positive);
        assert!(inside(&aliases, -1, 4));
        assert!(!inside(&aliases, -1, 1));
        assert!(!inside(&aliases, 0, 4));
        assert!(!inside(&aliases, -2, 4));
        assert!(!inside(&aliases, i64::MIN, 4));
        aliases.set_i32_value(&count, 2);
        assert!(inside(&aliases, -2, 4));
        assert!(!inside(&aliases, -3, 4));
        aliases.set_i32_value(&count, 0);
        assert!(!inside(&aliases, -1, 4));

        let mut unrelated = RawCellAddressAliases::default();
        unrelated.set_i32_value(&count, 4);
        assert!(!inside(&unrelated, -1, 4));
    }
}

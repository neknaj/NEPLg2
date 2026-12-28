//! 集約値の初期化範囲の合流
//! 同じ戻り値の中で表現できる範囲だけを扱う。異なる列挙子のため存在しない
//! 領域と長さ 0 の領域では、呼び出し側が読み出せるバイト数は 0 である。

use super::arguments::{owned_raw_field, projected_type};
use super::{InitializedRawByteRange, InitializedRawRangeUnit, Place, ResourceCheckState, Vec};
use crate::resource::model::{CellState, PlaceProjection};
use crate::resource::variant_name::variant_names_match;
use crate::types::TypeCtx;

/// 長さのフィールドは、所有者が存在するすべての列挙子で参照できる必要がある。
pub(in crate::resource) fn range_is_in_output(
    types: &TypeCtx,
    output: &Place,
    range: &InitializedRawByteRange,
) -> bool {
    if range.unit != InitializedRawRangeUnit::Bytes
        || range.address.root != output.root
        || range.count.root != output.root
        || !owned_raw_field(types, output, &range.address)
        || !types.is_copy(range.ty)
    {
        return false;
    }
    let Some(count) = range.count.suffix_after(output) else { return false };
    let Some(address) = range.address.suffix_after(output) else { return false };
    !count.is_empty()
        && projected_type(types, output.ty, count) == Some(types.i32())
        && count.iter().enumerate().all(|(i, step)| {
            !matches!(step, PlaceProjection::EnumPayload { .. })
                || address.starts_with(&count[..=i])
        })
}

pub(in crate::resource) fn preserve_returned_ranges(
    types: &TypeCtx,
    output: &Place,
    paths: &mut [ResourceCheckState],
) {
    if paths.len() < 2 || types.is_copy(output.ty) {
        return;
    }
    let mut candidates = Vec::new();
    for state in paths.iter() {
        for range in state.cells.initialized_raw_byte_ranges() {
            if range_is_in_output(types, output, range) && !candidates.contains(range) {
                candidates.push(range.clone());
            }
        }
    }
    for range in candidates {
        let valid = paths.iter().all(|state| {
            state.cells.initialized_raw_byte_ranges().contains(&range)
                || absent_or_empty(types, state, output, &range)
        });
        if valid {
            super::count::preserve(types, paths, output, &range.count);
            for state in paths.iter_mut() {
                state.cells.add_initialized_raw_byte_range(
                    &range.address, &range.count, range.unit, range.ty,
                );
            }
        }
    }
}

fn absent_or_empty(
    types: &TypeCtx,
    state: &ResourceCheckState,
    output: &Place,
    range: &InitializedRawByteRange,
) -> bool {
    if !matches!(state.cells.availability_state_with_types(types, output), CellState::Initialized(_)) {
        return false;
    }
    if absent(state, output, &range.address) {
        return true;
    }
    state.raw_aliases.i32_value(&range.count) == Some(0)
        && matches!(
            state.cells.availability_state_with_types(types, &range.count),
            CellState::Initialized(_)
        )
}

pub(super) fn absent(state: &ResourceCheckState, output: &Place, field: &Place) -> bool {
    absent_in(&state.variant_initializations, output, field)
}

pub(super) fn absent_in(
    variants: &crate::resource::initialized_variant::PendingVariantRawCellInitializations,
    output: &Place,
    field: &Place,
) -> bool {
    variants.range_variants().any(|(known, variant)| {
        known.suffix_after(output).is_some() && matches!(
            field.suffix_after(known),
            Some([PlaceProjection::EnumPayload { variant: expected }, ..])
                if !variant_names_match(variant, expected)
        )
    })
}

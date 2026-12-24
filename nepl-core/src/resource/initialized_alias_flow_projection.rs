use alloc::vec::Vec;

use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_flow::RawCellAddressReturnSummary;
use super::model::{Place, PlaceProjection, PlaceRoot, ResourceOffset};
use super::place_utils::{place_suffix_after_prefix, place_with_suffix};
use super::summary_projection::{
    resource_offset_from_shifted_scaled_i32, resource_offset_from_symbolic_shift,
};

/// 仮引数の位置を実引数に置換する。呼び出し先の一時変数と呼び出し元の
/// 同じ番号の一時変数は別の値なので、置換できないオフセットは未知とする。
pub(super) fn substitute_summary_projection_offsets(
    raw_aliases: Option<&RawCellAddressAliases>,
    projections: &[PlaceProjection],
    summary: &RawCellAddressReturnSummary,
    args: &[Place],
) -> Vec<PlaceProjection> {
    projections
        .iter()
        .map(|projection| {
            let PlaceProjection::StorageOffset(offset) = projection else {
                return projection.clone();
            };
            let (place, scale, shift) = match offset {
                ResourceOffset::Known(_) | ResourceOffset::Unknown => return projection.clone(),
                ResourceOffset::Symbolic { place } => (place, 1, 0),
                ResourceOffset::ScaledSymbolic { place, scale } => (place, *scale, 0),
                ResourceOffset::Offset { place, offset } => (place, 1, *offset),
                ResourceOffset::ScaledOffset {
                    place,
                    scale,
                    offset,
                } => (place, *scale, *offset),
            };
            let Some(actual) = substitute_summary_place(raw_aliases, place, summary, args) else {
                return PlaceProjection::StorageOffset(ResourceOffset::Unknown);
            };
            let value = match actual.root {
                PlaceRoot::I32Constant(value) if actual.projections.is_empty() => Some(value),
                _ => raw_aliases.and_then(|aliases| aliases.i32_value(&actual)),
            };
            let offset = match value {
                Some(value) => resource_offset_from_shifted_scaled_i32(value, shift, scale)
                    .unwrap_or(ResourceOffset::Unknown),
                None => resource_offset_from_symbolic_shift(actual, scale, shift),
            };
            PlaceProjection::StorageOffset(offset)
        })
        .collect()
}

fn substitute_summary_place(
    raw_aliases: Option<&RawCellAddressAliases>,
    place: &Place,
    summary: &RawCellAddressReturnSummary,
    args: &[Place],
) -> Option<Place> {
    if matches!(place.root, PlaceRoot::I32Constant(_)) && place.projections.is_empty() {
        return Some(place.clone());
    }
    for (parameter, argument) in summary.parameters.iter().zip(args) {
        let Some(suffix) = place_suffix_after_prefix(place, parameter) else {
            continue;
        };
        if suffix.is_empty() {
            return Some(argument.clone());
        }
        let suffix = substitute_summary_projection_offsets(raw_aliases, &suffix, summary, args);
        return Some(place_with_suffix(argument, &suffix, place.ty));
    }
    None
}

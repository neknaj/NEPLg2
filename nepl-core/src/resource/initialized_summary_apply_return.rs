use alloc::vec::Vec;
use crate::types::TypeCtx;

use super::cell_state::CellTable;
use super::cell_state_raw_range::{InitializedRawByteRange, ProjectedRawByteRanges};
use super::i32_scalar_return_facts::I32ScalarReturnAlias;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_summary::RawCellInitializationFunctionSummary;
use super::initialized_summary_byte_range_model::{
    RawCellInitializationReturnByteRange, RawCellInitializationReturnCount,
};
use super::model::Place;
use super::owner_extent_summary::instantiate_summary_type;
use super::summary_projection::instantiate_summary_suffix_on_base_with_types;

pub(super) fn apply_return_initialization_summary(
    types: &TypeCtx,
    cells: &mut CellTable,
    raw_aliases: &mut RawCellAddressAliases,
    output: &Place,
    args: &[Place],
    type_args: &[crate::types::TypeId],
    summary: &RawCellInitializationFunctionSummary,
) {
    if !summary.return_cells.is_empty() {
        mark_known_raw_address(raw_aliases, output);
    }
    for cell in &summary.return_cells {
        let Some(place) = instantiate_summary_suffix_on_base_with_types(
            types,
            args,
            Some(raw_aliases),
            output,
            &cell.suffix,
            instantiate_summary_type(&summary.type_params, type_args, cell.ty),
        ) else { continue; };
        cells.mark_initialized(&place);
        if cell.holds_raw_address {
            mark_known_raw_address(raw_aliases, &place);
        }
    }
    apply_return_byte_ranges(
        types, cells, raw_aliases, output, args, type_args,
        &summary.type_params, &summary.return_byte_ranges, &[],
    );
}

pub(super) fn apply_return_byte_ranges(
    types: &TypeCtx,
    cells: &mut CellTable,
    raw_aliases: &RawCellAddressAliases,
    output: &Place,
    args: &[Place],
    type_args: &[crate::types::TypeId],
    type_params: &[crate::types::TypeId],
    returned: &[RawCellInitializationReturnByteRange],
    scalar_aliases: &[I32ScalarReturnAlias],
) {
    let mut ranges = ProjectedRawByteRanges::default();
    let mut fields = Vec::new();
    for range in returned {
        let Some(address) = instantiate_summary_suffix_on_base_with_types(
            types,
            args,
            Some(raw_aliases),
            output,
            &range.address_suffix,
            instantiate_summary_type(type_params, type_args, range.address_ty),
        ) else { continue; };
        let count = match &range.count {
            RawCellInitializationReturnCount::ReturnValueProjection { suffix, ty } => {
                let Some(place) = instantiate_summary_suffix_on_base_with_types(
                    types,
                    args,
                    Some(raw_aliases),
                    output,
                    suffix,
                    instantiate_summary_type(type_params, type_args, *ty),
                ) else { continue; };
                place
            }
            RawCellInitializationReturnCount::KnownI32 { value, ty } => Place::i32_constant(
                *value,
                instantiate_summary_type(type_params, type_args, *ty),
            ),
        };
        let ty = instantiate_summary_type(type_params, type_args, range.ty);
        ranges.push(&address, &count, range.unit, ty, raw_aliases);
        // 借用したポインタが代表になっても、移動先の所有領域と長さの
        // 対応を保つ。移動を確認できるのは、移動先が代表である場合と、
        // 同じ型と長さの範囲が既にその位置へ移されている場合である。
        let field = InitializedRawByteRange { address, count, unit: range.unit, ty };
        if !super::initialized_prefix_proof::range_is_in_output(types, output, &field) {
            continue;
        }
        let count = raw_aliases.canonicalize_range_count(&field.count);
        let owner = raw_aliases.canonicalize(&field.address) == field.address;
        if owner && count == field.count {
            continue;
        }
        if owner || cells.initialized_raw_byte_ranges().iter().any(|stored| {
            stored.address == field.address && stored.unit == field.unit && stored.ty == field.ty
                && (raw_aliases.canonicalize_range_count(&stored.count) == count
                    || argument_is_returned_count(
                        types, args, scalar_aliases, &stored.count, output, &field.count,
                    ))
        }) {
            fields.push(field);
        }
    }
    ranges.apply(cells);
    cells.extend_initialized_raw_byte_ranges(fields);
}

/// 計算直後の一時値は、呼び出し後の安定した別名に含まれない。
/// 呼び出し時の長さと同じ実引数を、対応するフィールドへ直接移した場合に限り、
/// 呼び出し先の整数要約から両者の一致を確認する。
fn argument_is_returned_count(
    types: &TypeCtx,
    args: &[Place],
    aliases: &[I32ScalarReturnAlias],
    count: &Place,
    output: &Place,
    field: &Place,
) -> bool {
    let Some(path) = field.suffix_after(output) else { return false };
    types.resolve_id(count.ty) == types.i32() && aliases.iter().any(|alias| {
        alias.parameter_projection.is_empty()
            && types.resolve_id(alias.scalar_ty) == types.i32()
            && args.get(alias.parameter_index) == Some(count)
            && alias.return_projection == path
    })
}

pub(super) fn mark_known_raw_address(raw_aliases: &mut RawCellAddressAliases, place: &Place) {
    raw_aliases.ensure_marked(place);
}

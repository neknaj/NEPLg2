extern crate alloc;

use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId};

use super::cell_state::CellTable;
use super::cell_state_raw_access::exact_address_suffix;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_str_layout::is_str_input_storage;
use super::initialized_summary_byte_range_model::RawCellInitializationParamByteRange;
use super::initialized_summary_cells::summarize_initialized_suffix;
use super::initialized_summary_param_byte_range_count::collect_param_count_sources;
use super::model::{Place, ResourceLocal};
use super::summary_projection::SummaryProjection;

pub(super) fn collect_param_initialized_raw_byte_ranges(
    out: &mut Vec<RawCellInitializationParamByteRange>,
    types: &TypeCtx,
    cells: &CellTable,
    raw_aliases: &RawCellAddressAliases,
    params: &[ResourceLocal],
) {
    for range in cells.initialized_raw_byte_ranges() {
        let address_suffixes =
            collect_param_value_suffixes(types, raw_aliases, range.address(), params);
        if address_suffixes.is_empty() {
            continue;
        }
        let count_sources =
            collect_param_count_sources(types, cells, raw_aliases, range.count(), params);
        for (address_param_index, address_suffix, address_ty) in &address_suffixes {
            for count in &count_sources {
                push_unique_param_byte_range(
                    out,
                    RawCellInitializationParamByteRange {
                        address_param_index: *address_param_index,
                        address_suffix: address_suffix.clone(),
                        address_ty: *address_ty,
                        count: count.clone(),
                        unit: range.unit(),
                        ty: range.ty(),
                    },
                );
            }
        }
    }
}

pub(super) fn collect_param_value_suffixes(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    value: &Place,
    params: &[ResourceLocal],
) -> Vec<(usize, Vec<SummaryProjection>, TypeId)> {
    let mut out = Vec::new();
    for value_alias in raw_aliases.aliases_for(value) {
        for (param_index, param) in params.iter().enumerate() {
            for param_alias in raw_aliases.aliases_for(&param.place) {
                let Some(suffix) = exact_address_suffix(&value_alias, &param_alias)
                    .filter(|path| !is_str_input_storage(types, param.place.ty, path))
                    .and_then(|path| summarize_initialized_suffix(types, params, raw_aliases, path))
                else {
                    continue;
                };
                push_unique_param_suffix(&mut out, param_index, suffix, value_alias.ty);
            }
        }
    }
    out
}

fn push_unique_param_byte_range(
    ranges: &mut Vec<RawCellInitializationParamByteRange>,
    range: RawCellInitializationParamByteRange,
) {
    if !ranges.iter().any(|existing| existing == &range) {
        ranges.push(range);
    }
}

fn push_unique_param_suffix(
    suffixes: &mut Vec<(usize, Vec<SummaryProjection>, TypeId)>,
    param_index: usize,
    suffix: Vec<SummaryProjection>,
    ty: TypeId,
) {
    if !suffixes
        .iter()
        .any(|(existing_param_index, existing_suffix, existing_ty)| {
            *existing_param_index == param_index && existing_suffix == &suffix && *existing_ty == ty
        })
    {
        suffixes.push((param_index, suffix, ty));
    }
}

extern crate alloc;

use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId};

use super::cell_state::CellTable;
use super::cell_state_raw_access::exact_address_suffix;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_summary_byte_range_model::RawCellInitializationReturnByteRange;
use super::initialized_summary_return_byte_range_count::collect_return_count_sources;
use super::initialized_summary_cells::summarize_initialized_suffix;
use super::model::{Place, ResourceLocal};
use super::summary_projection::SummaryProjection;

pub(super) fn collect_return_initialized_raw_byte_ranges(
    out: &mut Vec<RawCellInitializationReturnByteRange>,
    types: &TypeCtx,
    params: &[ResourceLocal],
    cells: &CellTable,
    raw_aliases: &RawCellAddressAliases,
    value: &Place,
) {
    let ranges = cells.initialized_raw_byte_ranges();
    if ranges.is_empty() {
        return;
    }
    let return_aliases = raw_aliases.aliases_for(value);
    for range in ranges {
        let address_suffixes =
            collect_return_value_suffixes(types, params, raw_aliases, range.address(), &return_aliases);
        if address_suffixes.is_empty() {
            continue;
        }
        let count_sources =
            collect_return_count_sources(types, params, cells, raw_aliases, range.count(), &return_aliases);
        for (address_suffix, address_ty) in &address_suffixes {
            for count in &count_sources {
                push_unique_return_byte_range(
                    out,
                    RawCellInitializationReturnByteRange {
                        address_suffix: address_suffix.clone(),
                        address_ty: *address_ty,
                        count: count.clone(),
                        count_nonnegative: false,
                        unit: range.unit(),
                        ty: range.ty(),
                    },
                );
            }
        }
    }
}

fn collect_return_value_suffixes(
    types: &TypeCtx,
    params: &[ResourceLocal],
    raw_aliases: &RawCellAddressAliases,
    value: &Place,
    return_aliases: &[Place],
) -> Vec<(Vec<SummaryProjection>, TypeId)> {
    let mut out = Vec::new();
    for value_alias in raw_aliases.aliases_for(value) {
        for return_alias in return_aliases {
            let Some(suffix) = exact_address_suffix(&value_alias, return_alias)
                .and_then(|path| summarize_initialized_suffix(types, params, raw_aliases, path))
            else {
                continue;
            };
            push_unique_return_suffix(&mut out, suffix, value_alias.ty);
        }
    }
    out
}

fn push_unique_return_byte_range(
    ranges: &mut Vec<RawCellInitializationReturnByteRange>,
    range: RawCellInitializationReturnByteRange,
) {
    if !ranges.iter().any(|existing| existing == &range) {
        ranges.push(range);
    }
}

fn push_unique_return_suffix(
    suffixes: &mut Vec<(Vec<SummaryProjection>, TypeId)>,
    suffix: Vec<SummaryProjection>,
    ty: TypeId,
) {
    if !suffixes
        .iter()
        .any(|(existing_suffix, existing_ty)| existing_suffix == &suffix && *existing_ty == ty)
    {
        suffixes.push((suffix, ty));
    }
}

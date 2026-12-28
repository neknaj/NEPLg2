extern crate alloc;

use alloc::vec::Vec;

use crate::types::TypeCtx;

use super::cell_state::{exact_raw_cell_suffix_after_address, CellTable};
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_summary::RawCellInitializationReturnCell;
use super::model::{CellState, Place, PlaceProjection, ResourceLocal};
use super::summary_projection::{
    summary_suffix_for_params_with_offset_aliases, SummaryOffset, SummaryProjection,
};

/// 呼び出し元に引き継ぐ初期化の根拠を、定数と仮引数で表せる位置に限る。
/// オフセットが不明な書き込みを特定の位置への書き込みとして扱わない。
pub(super) fn summarize_initialized_suffix(
    types: &TypeCtx,
    params: &[ResourceLocal],
    raw_aliases: &RawCellAddressAliases,
    suffix: &[PlaceProjection],
) -> Option<Vec<SummaryProjection>> {
    let suffix = summary_suffix_for_params_with_offset_aliases(
        params, Some(types), Some(raw_aliases), suffix,
    )?;
    if suffix.iter().any(|projection| {
        matches!(projection, SummaryProjection::StorageOffset(SummaryOffset::Unknown))
    }) {
        return None;
    }
    Some(suffix)
}

pub(super) fn collect_return_initialized_raw_cells(
    out: &mut Vec<RawCellInitializationReturnCell>,
    types: &TypeCtx,
    params: &[ResourceLocal],
    cells: &CellTable,
    raw_aliases: &RawCellAddressAliases,
    value: &Place,
) {
    let return_aliases = raw_aliases.aliases_for(value);
    for entry in cells.entries() {
        if !matches!(entry.state, CellState::Initialized(_)) {
            continue;
        }
        let holds_raw_address = raw_aliases.value_is_known_raw_address(&entry.place);
        if let Some(suffix) = exact_raw_cell_suffix_after_address(&entry.place, value)
            .and_then(|path| summarize_initialized_suffix(types, params, raw_aliases, path))
        {
            push_unique_return_cell(
                out,
                RawCellInitializationReturnCell {
                    suffix,
                    ty: entry.place.ty,
                    holds_raw_address,
                },
            );
        }
        for cell_alias in raw_aliases.cell_aliases_for(&entry.place) {
            for return_alias in &return_aliases {
                let Some(suffix) = exact_raw_cell_suffix_after_address(&cell_alias, return_alias)
                    .and_then(|path| summarize_initialized_suffix(types, params, raw_aliases, path))
                else {
                    continue;
                };
                push_unique_return_cell(
                    out,
                    RawCellInitializationReturnCell {
                        suffix,
                        ty: entry.place.ty,
                        holds_raw_address,
                    },
                );
            }
        }
    }
}

fn push_unique_return_cell(
    cells: &mut Vec<RawCellInitializationReturnCell>,
    cell: RawCellInitializationReturnCell,
) {
    if !cells.iter().any(|existing| existing == &cell) {
        cells.push(cell);
    }
}

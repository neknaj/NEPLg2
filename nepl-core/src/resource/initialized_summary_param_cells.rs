extern crate alloc;

use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeKind};

use super::cell_state::{exact_raw_cell_suffix_after_address, CellTable};
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_str_layout::is_str_input_storage;
use super::initialized_summary::RawCellInitializationParamCell;
use super::initialized_summary_cells::summarize_initialized_suffix;
use super::model::{CellState, PlaceProjection, ResourceLocal};

pub(super) fn collect_param_initialized_raw_cells(
    out: &mut Vec<RawCellInitializationParamCell>,
    types: &TypeCtx,
    cells: &CellTable,
    raw_aliases: &RawCellAddressAliases,
    params: &[ResourceLocal],
) {
    for (param_index, param) in params.iter().enumerate() {
        let param_aliases = raw_aliases.aliases_for(&param.place);
        let shared_target = match types.get_ref(types.resolve_named_type_id(types.resolve_id(param.place.ty))) {
            TypeKind::Reference(target, false) => Some(*target),
            _ => None,
        };
        for entry in cells.entries() {
            if !matches!(entry.state, CellState::Initialized(_)) {
                continue;
            }
            let holds_raw_address = raw_aliases.value_is_known_raw_address(&entry.place);
            for cell_alias in raw_aliases.cell_aliases_for(&entry.place) {
                for param_alias in &param_aliases {
                    let Some(suffix) = exact_raw_cell_suffix_after_address(&cell_alias, param_alias)
                        // 共有参照先の値自体は呼び出し前から初期化されている。
                        // その値を代入として再適用すると、配下に記録した領域の情報を失う。
                        // 値の内部を経由する書き込みと可変参照への代入は保持する。
                        .filter(|path| {
                            !matches!(*path, [PlaceProjection::Deref])
                                || !shared_target.is_some_and(|target| types.same_type(target, entry.place.ty))
                        })
                        .filter(|path| !is_str_input_storage(types, param.place.ty, path))
                        .and_then(|path| {
                            summarize_initialized_suffix(types, params, raw_aliases, path)
                        })
                    else {
                        continue;
                    };
                    push_unique_param_cell(
                        out,
                        RawCellInitializationParamCell {
                            param_index,
                            suffix,
                            ty: entry.place.ty,
                            holds_raw_address,
                        },
                    );
                }
            }
        }
    }
}

fn push_unique_param_cell(
    cells: &mut Vec<RawCellInitializationParamCell>,
    cell: RawCellInitializationParamCell,
) {
    if !cells.iter().any(|existing| existing == &cell) {
        cells.push(cell);
    }
}

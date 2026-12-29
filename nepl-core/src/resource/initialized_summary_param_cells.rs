extern crate alloc;

use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeKind};

use super::cell_state::{exact_raw_cell_suffix_after_address, CellTable};
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_str_layout::is_str_input_storage;
use super::initialized_summary::RawCellInitializationParamCell;
use super::initialized_summary_cells::{initialized_raw_cells, summarize_initialized_suffix};
use super::model::{PlaceProjection, ResourceLocal};

pub(super) fn collect_param_initialized_raw_cells(
    out: &mut Vec<RawCellInitializationParamCell>,
    types: &TypeCtx,
    cells: &CellTable,
    raw_aliases: &RawCellAddressAliases,
    params: &[ResourceLocal],
) {
    if params.is_empty() {
        return;
    }
    let mut entries = initialized_raw_cells(cells, raw_aliases).peekable();
    if entries.peek().is_none() {
        return;
    }
    // セルの別名は仮引数に依存しない。仮引数側の別名だけを保持し、
    // 各セルの別名をすべての仮引数と照合した後で破棄する。
    let inputs = params.iter().map(|param| {
        let ty = types.resolve_named_type_id(types.resolve_id(param.place.ty));
        let shared_target = match types.get_ref(ty) {
            TypeKind::Reference(target, false) => Some(*target),
            _ => None,
        };
        (raw_aliases.aliases_for(&param.place), shared_target)
    }).collect::<Vec<_>>();
    let start = out.len();
    for (place, cell_aliases, holds_raw_address) in entries {
        for (param_index, (param_aliases, shared_target)) in inputs.iter().enumerate() {
            let param = &params[param_index];
            for cell_alias in &cell_aliases {
                for param_alias in param_aliases {
                    let Some(suffix) = exact_raw_cell_suffix_after_address(cell_alias, param_alias)
                        // 共有参照先の値自体は呼び出し前から初期化されている。
                        // その値を代入として再適用すると、配下に記録した領域の情報を失う。
                        // 値の内部を経由する書き込みと可変参照への代入は保持する。
                        .filter(|path| {
                            !matches!(*path, [PlaceProjection::Deref])
                                || !shared_target.is_some_and(|target| types.same_type(target, place.ty))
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
                            ty: place.ty,
                            holds_raw_address,
                        },
                    );
                }
            }
        }
    }
    // 不動点の比較と呼び出し側での再生に使うため、仮引数内の順序も保持する。
    if inputs.len() > 1 {
        out[start..].sort_by_key(|cell| cell.param_index);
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

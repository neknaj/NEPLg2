extern crate alloc;

use alloc::vec::Vec;

use super::cell_state::CellTable;
use super::cell_state_raw_access::exact_address_suffix;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_summary_byte_range_model::RawCellInitializationReturnCount;
use crate::types::TypeCtx;
use super::initialized_summary_cells::summarize_initialized_suffix;
use super::model::{CellState, Place, ResourceLocal};

pub(super) fn collect_return_count_sources(
    types: &TypeCtx,
    params: &[ResourceLocal],
    cells: &CellTable,
    raw_aliases: &RawCellAddressAliases,
    count: &Place,
    return_aliases: &[Place],
) -> Vec<RawCellInitializationReturnCount> {
    let original = count;
    let count = raw_aliases.canonicalize_scalar(original);
    let mut out = Vec::new();
    // 通常復帰する枝の等式によって、可変の長さにも一意な値が定まる場合がある。
    // 上限だけが既知のとき、未初期化部分をその長さに含めない。
    let bounds = raw_aliases.i32_bounds_with_context(&count, &mut Default::default());
    if bounds.min >= 0 && bounds.min == bounds.max {
        push_unique_return_count(
            &mut out,
            RawCellInitializationReturnCount::KnownI32 {
                value: bounds.min,
                ty: count.ty,
            },
        );
    }
    // 関数の戻り値をそのまま返すとき、集約値の根だけに初期化の記録があり、
    // 長さのフィールドに独立した記録がない場合がある。上書きや移動があれば
    // 子の状態を優先し、値として含まれる射影だけを呼び出し元へ渡す。
    // 別名の代表が仮引数であっても、構築時に記録した戻り値の射影は有効である。
    for count in core::iter::once(&count).chain((original != &count).then_some(original)) {
        if types.resolve_id(count.ty) != types.i32()
            || !matches!(cells.availability_state(count), CellState::Initialized(_))
        {
            continue;
        }
        use super::model::PlaceProjection;
        for root in return_aliases {
            let Some(path) = count.suffix_after(root) else { continue };
            if path.is_empty() || !path.iter().all(|step| matches!(
                step,
                PlaceProjection::Field { .. } | PlaceProjection::TupleField { .. }
                    | PlaceProjection::EnumPayload { .. }
            )) {
                continue;
            }
            if let Some(suffix) = summarize_initialized_suffix(types, params, raw_aliases, path) {
                push_unique_return_count(
                    &mut out,
                    RawCellInitializationReturnCount::ReturnValueProjection { suffix, ty: count.ty },
                );
            }
        }
    }
    for entry in cells.entries() {
        if !matches!(entry.state, CellState::Initialized(_)) {
            continue;
        }
        if raw_aliases.canonicalize_scalar(&entry.place) != count {
            continue;
        }
        for entry_alias in raw_aliases.aliases_for(&entry.place) {
            for return_alias in return_aliases {
                let Some(suffix) = exact_address_suffix(&entry_alias, return_alias)
                    .and_then(|path| summarize_initialized_suffix(types, params, raw_aliases, path))
                else {
                    continue;
                };
                push_unique_return_count(
                    &mut out,
                    RawCellInitializationReturnCount::ReturnValueProjection {
                        suffix,
                        ty: entry_alias.ty,
                    },
                );
            }
        }
    }
    out
}

fn push_unique_return_count(
    counts: &mut Vec<RawCellInitializationReturnCount>,
    count: RawCellInitializationReturnCount,
) {
    if !counts.iter().any(|existing| existing == &count) {
        counts.push(count);
    }
}

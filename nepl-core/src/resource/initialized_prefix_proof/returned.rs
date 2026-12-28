//! 関数の要約に保存する初期化済み範囲と長さの下限
//! 戻り値の中で所有領域と長さが対になっている場合だけ、長さの
//! フィールドが非負であるという条件を呼び出し元に伝える。

use super::count::apply_bound;
use super::join::{absent_in, range_is_in_output};
use super::{
    CellTable, I32ValueCondition, InitializedRawByteRange, Place, RawCellAddressAliases,
    RawCellInitializationReturnByteRange,
};
use crate::resource::initialized_summary_byte_range_model::RawCellInitializationReturnCount;
use crate::resource::initialized_variant::PendingVariantRawCellInitializations;
use crate::resource::model::CellState;
use crate::resource::summary_projection::instantiate_summary_suffix_on_base_with_types;
use crate::types::TypeCtx;

/// 所有者と長さは、同じ戻り値から得られる固定射影でなければならない。
/// ポインタを介する参照、変位、異なる列挙子の組み合わせを除外する。
pub(in crate::resource) fn returned_count_field(
    types: &TypeCtx,
    output: &Place,
    range: &RawCellInitializationReturnByteRange,
) -> Option<InitializedRawByteRange> {
    let RawCellInitializationReturnCount::ReturnValueProjection { suffix, ty } = &range.count
    else { return None };
    if types.resolve_id(*ty) != types.i32() || types.resolve_id(range.address_ty) != types.i32() {
        return None;
    }
    let address = instantiate_summary_suffix_on_base_with_types(
        types, &[], None, output, &range.address_suffix, range.address_ty,
    )?;
    let count = instantiate_summary_suffix_on_base_with_types(
        types, &[], None, output, suffix, *ty,
    )?;
    if address == count {
        return None;
    }
    let field = InitializedRawByteRange { address, count, unit: range.unit, ty: range.ty };
    range_is_in_output(types, output, &field).then_some(field)
}

/// すべての復帰経路の共通部分を求めた後で、非負の条件を独立に照合する。
pub(in crate::resource) fn record_count_bounds(
    types: &TypeCtx,
    cells: &CellTable,
    aliases: &RawCellAddressAliases,
    variants: &PendingVariantRawCellInitializations,
    output: &Place,
    ranges: &mut [RawCellInitializationReturnByteRange],
) {
    for range in ranges {
        range.count_nonnegative = returned_count_field(types, output, range).is_some_and(|field| {
            cells.initialized_raw_byte_ranges().contains(&field)
                && !absent_in(variants, output, &field.count)
                && matches!(
                    cells.availability_state_with_types(types, &field.count),
                    CellState::Initialized(_)
                )
                && aliases.i32_condition_is_known_true(&field.count, I32ValueCondition::NonNegative)
        });
    }
}

/// 事前条件を満たし、同じアドレス、長さ、単位、要素型の範囲が
/// 呼び出し元にも成立した場合にだけ、長さの下限を復元する。
pub(in crate::resource) fn apply_count_bounds(
    types: &TypeCtx,
    cells: &CellTable,
    aliases: &mut RawCellAddressAliases,
    output: &Place,
    ranges: &[RawCellInitializationReturnByteRange],
) {
    for range in ranges.iter().filter(|range| range.count_nonnegative) {
        let Some(field) = returned_count_field(types, output, range) else { continue };
        if cells.initialized_raw_byte_ranges().contains(&field) {
            apply_bound(aliases, output, &field.count);
        }
    }
}

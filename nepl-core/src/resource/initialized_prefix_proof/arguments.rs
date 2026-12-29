//! 実引数の範囲を同じ型の仮引数まで投影する。アドレスと長さを別々に
//! 確認し、呼び出し側の局所変数や未確定の変位を持ち込まない。

use super::{CellTable, I32ValueCondition, InitializedRawByteRange, InitializedRawRangeUnit};
use super::{Place, RawCellAddressAliases, ResourceFunction, Vec};
use crate::resource::collection_slot_owner_carrier::type_carries_collection_slot_owner;
use crate::resource::compiler_memory_place::{mem_ptr_raw_field_place, region_token_raw_field_place};
use crate::resource::i32_scalar_return_facts::I32ScalarReturnAlias;
use crate::resource::model::{CellState, PlaceProjection};
use crate::resource::place_utils::{place_with_suffix, projection_result_type};
use crate::resource_primitives::{type_is_owner_token, type_is_raw_pointer};
use crate::types::{TypeCtx, TypeId};

mod borrowed;

pub(in crate::resource) fn project_input_ranges(
    types: &TypeCtx,
    function: &ResourceFunction,
    cells: &CellTable,
    aliases: &RawCellAddressAliases,
    args: &[Place],
    returned: &[I32ScalarReturnAlias],
) -> Vec<InitializedRawByteRange> {
    let mut out = Vec::new();
    if args.len() != function.params.len() || args.iter().zip(&function.params)
        .any(|(arg, param)| !types.same_type(arg.ty, param.place.ty))
    {
        return out;
    }
    for range in cells.initialized_raw_byte_ranges() {
        if range.unit != InitializedRawRangeUnit::Bytes || !types.is_copy(range.ty) {
            continue;
        }
        for (owner_index, input) in args.iter().enumerate() {
            let Some(suffix) = range.address.suffix_after(input) else { continue };
            if !matches!(cells.availability_state(input), CellState::Moved)
                || !owned_raw_field(types, input, &range.address)
            {
                continue;
            }
            let owner = &function.params[owner_index].place;
            let address = place_with_suffix(owner, suffix, range.address.ty);
            for (arg, param) in args.iter().zip(&function.params) {
                let Some(path) = range.count.suffix_after(arg) else { continue };
                if projected_type(types, arg.ty, path) != Some(types.i32())
                    || !aliases.i32_condition_is_known_true(
                        &range.count, I32ValueCondition::NonNegative,
                    )
                {
                    continue;
                }
                let count = place_with_suffix(&param.place, path, types.i32());
                let mapped = InitializedRawByteRange {
                    address: address.clone(),
                    count,
                    unit: range.unit,
                    ty: range.ty,
                };
                if !out.contains(&mapped) {
                    out.push(mapped);
                }
            }
        }
    }
    // 既に証明した範囲を優先し、未使用領域については長さ 0 の範囲で補う。
    // 仮引数側に渡すのは初期化範囲だけで、使用量の定数性は仮定しない。
    project_empty_ranges(types, function, cells, aliases, args, returned, &mut out);
    borrowed::project(types, function, cells, aliases, args, &mut out);
    // 移動元と長さの対応を確定してから、呼び出し元で範囲を発見した順序だけを除く。
    // 検査の前提と再利用の照合に同じ順序を使う。
    out.sort_unstable();
    out
}

fn project_empty_ranges(
    types: &TypeCtx,
    function: &ResourceFunction,
    cells: &CellTable,
    aliases: &RawCellAddressAliases,
    args: &[Place],
    returned: &[I32ScalarReturnAlias],
    out: &mut Vec<InitializedRawByteRange>,
) {
    if !types.is_copy(types.u8()) {
        return;
    }
    // 所有領域と使用量を別々の引数で渡す場合にも、長さ 0 の範囲は
    // 書き込みを必要としない。初期化された整数のうち、値が 0 と
    // 確定した引数だけを、その引数に対応する仮引数で表す。
    let mut zero_counts = Vec::new();
    for (index, (arg, param)) in args.iter().zip(&function.params).enumerate() {
        if types.resolve_id(arg.ty) == types.i32()
            && matches!(cells.availability_state(arg), CellState::Initialized(_))
            && aliases.direct_i32_value(arg) == Some(0)
        {
            let returned_field = returned.iter().any(|alias| {
                alias.parameter_index == index && alias.parameter_projection.is_empty()
                    && !alias.return_projection.is_empty()
                    && types.resolve_id(alias.scalar_ty) == types.i32()
            });
            zero_counts.push((&param.place, returned_field));
        }
    }
    for (arg, param) in args.iter().zip(&function.params) {
        if types.is_copy(arg.ty) || !matches!(cells.availability_state(arg), CellState::Moved) {
            continue;
        }
        let mut lengths = Vec::new();
        for field in aliases.i32_facts.constant_candidates() {
            let Some(path) = field.suffix_after(arg) else { continue };
            if path.is_empty() || lengths.contains(&path)
                || projected_type(types, arg.ty, path) != Some(types.i32())
                || aliases.direct_i32_value(field) != Some(0)
            {
                continue;
            }
            lengths.push(path);
        }
        if lengths.is_empty() && zero_counts.is_empty() {
            continue;
        }
        let base = &param.place;
        for leaf in crate::resource::owner_summary_leaf::owner_leaf_places(types, base) {
            if !owned_raw_field(types, base, &leaf.place) {
                continue;
            }
            let fields = lengths.iter().filter_map(|count| {
                // アドレスの選択時に存在が確定するフィールドだけを長さに使う。
                if count.iter().enumerate().any(|(index, step)| {
                    matches!(step, PlaceProjection::EnumPayload { .. })
                        && !leaf.suffix.starts_with(&count[..=index])
                }) {
                    return None;
                }
                Some(place_with_suffix(base, count, types.i32()))
            });
            for count in fields {
                add_empty_range(types, &leaf.place, count, out);
            }
            if zero_counts.is_empty() {
                continue;
            }
            // 同一の所有者に長さがあるとき、無関係な添字や増分の初期値で
            // 再検査の条件を増やさない。別の引数を戻り値に格納する場合は
            // その引数との対応も検査する。証明済みの範囲はすべて保持する。
            let has_length = out.iter().any(|range| {
                range.address == leaf.place && range.ty == types.u8()
                    && super::range_is_in_output(types, base, range)
            });
            for &(count, returned_field) in &zero_counts {
                if !has_length || returned_field {
                    add_empty_range(types, &leaf.place, count.clone(), out);
                }
            }
        }
    }
}

fn add_empty_range(
    types: &TypeCtx, address: &Place, count: Place, out: &mut Vec<InitializedRawByteRange>,
) {
    let range = InitializedRawByteRange {
        address: address.clone(),
        count,
        unit: InitializedRawRangeUnit::Bytes,
        ty: types.u8(),
    };
    if !out.contains(&range) {
        out.push(range);
    }
}

pub(super) fn projected_type(
    types: &TypeCtx,
    base: TypeId,
    path: &[PlaceProjection],
) -> Option<TypeId> {
    let mut ty = base;
    for step in path {
        if !matches!(step, PlaceProjection::Field { .. } | PlaceProjection::TupleField { .. }
            | PlaceProjection::EnumPayload { .. })
        {
            return None;
        }
        ty = projection_result_type(types, ty, step)?;
    }
    Some(types.resolve_id(ty))
}

fn raw_field_parent(types: &TypeCtx, root: &Place, address: &Place) -> Option<Place> {
    let [prefix @ .., PlaceProjection::Field { .. }] = address.suffix_after(root)? else {
        return None;
    };
    let ty = projected_type(types, root.ty, prefix)?;
    Some(place_with_suffix(root, prefix, ty))
}

pub(in crate::resource) fn owned_raw_field(types: &TypeCtx, root: &Place, address: &Place) -> bool {
    let Some(owner) = raw_field_parent(types, root, address) else { return false };
    type_is_owner_token(types, owner.ty)
        && !type_carries_collection_slot_owner(types, owner.ty)
        && region_token_raw_field_place(types, &owner, types.i32()) == *address
}

/// アドレスを記録する際は借用したポインタも追跡する。所有値の
/// 初期化範囲を返す証明では、引き続き所有者のフィールドだけを扱う。
pub(in crate::resource) fn raw_address_field(types: &TypeCtx, root: &Place, address: &Place) -> bool {
    let Some(holder) = raw_field_parent(types, root, address) else { return false };
    if type_is_raw_pointer(types, holder.ty) {
        mem_ptr_raw_field_place(types, &holder, types.i32()) == *address
    } else {
        type_is_owner_token(types, holder.ty)
            && region_token_raw_field_place(types, &holder, types.i32()) == *address
    }
}

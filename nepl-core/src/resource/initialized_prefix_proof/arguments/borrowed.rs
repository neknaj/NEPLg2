//! 読み取り専用の参照を経由する型付き転送。
//! 呼び出し元で初期化済みの領域に含まれる部分だけを、仮引数の参照先と
//! 要素数で表す。実引数の格納場所や別名の集合は呼び出し先に渡さない。

use super::{CellState, CellTable, I32ValueCondition, InitializedRawByteRange, InitializedRawRangeUnit};
use super::{Place, RawCellAddressAliases, ResourceFunction, TypeCtx, TypeId, Vec};
use crate::layout::storage_size_bytes;
use crate::resource::cell_state_raw_access::address_is_identifiable;
use crate::resource::compiler_memory_place::mem_ptr_raw_field_place;
use crate::resource::place_utils::reference_target_place;
use crate::resource_primitives::type_is_raw_pointer;
use crate::types::TypeKind;

#[cfg(test)]
mod tests;

fn byte_pointer(types: &TypeCtx, ty: TypeId) -> Option<(TypeId, TypeId)> {
    let TypeKind::Reference(ptr, false) = types.get_ref(types.resolve_id(ty)) else {
        return None;
    };
    if !type_is_raw_pointer(types, *ptr) {
        return None;
    }
    let TypeKind::Apply { args, .. } = types.get_ref(types.resolve_id(*ptr)) else {
        return None;
    };
    let [element] = args.as_slice() else { return None };
    if !types.is_copy(*element) || storage_size_bytes(types, *element) != 1 {
        return None;
    }
    Some((*ptr, types.resolve_named_type_id(types.resolve_id(*element))))
}

pub(super) fn project(
    types: &TypeCtx,
    function: &ResourceFunction,
    cells: &CellTable,
    aliases: &RawCellAddressAliases,
    args: &[Place],
    out: &mut Vec<InitializedRawByteRange>,
) {
    if cells.initialized_raw_byte_ranges().is_empty() {
        return;
    }
    for (arg, param) in args.iter().zip(&function.params) {
        let Some((pointer, element)) = byte_pointer(types, arg.ty) else { continue };
        if !matches!(cells.availability_state(arg), CellState::Initialized(_)) {
            continue;
        }
        let borrowed = reference_target_place(arg, pointer);
        let origin = aliases.canonicalize(&borrowed);
        let field = mem_ptr_raw_field_place(types, &origin, types.i32());
        let source = aliases.canonicalize(&field);
        if !address_is_identifiable(&source) || !aliases.conditional_aliases_for(&field).is_empty() {
            continue;
        }
        // 呼び出し先で移動した所有者の解放や再確保が、同時に借用した
        // 転送元を失効させ得る場合には、独立した領域として扱わない。
        let possible = aliases.possible_aliases_for(&source);
        if args.iter().any(|input| {
            matches!(cells.availability_state(input), CellState::Moved)
                && possible.iter().any(|a| a.suffix_after(input).is_some())
        }) {
            continue;
        }
        let address = mem_ptr_raw_field_place(
            types, &reference_target_place(&param.place, pointer), types.i32(),
        );
        for (count, length) in args.iter().zip(&function.params) {
            if types.resolve_id(count.ty) != types.i32()
                || !matches!(cells.availability_state(count), CellState::Initialized(_))
                || !aliases.i32_condition_is_known_true(count, I32ValueCondition::NonNegative)
                || !cells.initialized_raw_byte_ranges().iter().any(|range| {
                    range.covers_typed_source(types, aliases, &source, count, element, 1)
                })
            {
                continue;
            }
            let range = InitializedRawByteRange {
                address: address.clone(),
                count: length.place.clone(),
                unit: InitializedRawRangeUnit::Bytes,
                ty: element,
            };
            if !out.contains(&range) {
                out.push(range);
            }
        }
    }
}

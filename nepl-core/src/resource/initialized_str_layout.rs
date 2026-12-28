use crate::types::{TypeCtx, TypeId, TypeKind};

use super::cell_state::CellTable;
use super::cell_state_raw_range::InitializedRawRangeUnit;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{I32ValueCondition, Place, PlaceProjection, ResourceOffset};
use super::place_utils::raw_memory_cell_place;

const DATA_OFFSET: usize = 4;

pub(super) fn seed_str_storage_layout(
    types: &TypeCtx,
    cells: &mut CellTable,
    raw_aliases: &mut RawCellAddressAliases,
    place: &Place,
) {
    if !type_is_str(types, place.ty) {
        return;
    }
    if !raw_aliases.contains_exact(place) {
        raw_aliases.mark(place);
    }
    let header_cell = raw_memory_cell_place(place, types.i32());
    cells.mark_initialized(&header_cell);
    raw_aliases.add_i32_condition(&header_cell, I32ValueCondition::NonNegative);

    let data = place.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(DATA_OFFSET)),
        types.i32(),
    );
    cells.add_initialized_raw_byte_range(
        &data,
        &header_cell,
        InitializedRawRangeUnit::Bytes,
        types.u8(),
    );
    cells.add_initialized_raw_byte_range(
        &data,
        &header_cell,
        InitializedRawRangeUnit::Bytes,
        types.i32(),
    );
}

/// 長さの値は文字列のヘッダに属する。文字列のアドレス自体には代入しない。
pub(super) fn record_literal_length(
    types: &TypeCtx,
    aliases: &mut RawCellAddressAliases,
    literal: &Place,
    bytes: i32,
) {
    if bytes >= 0 && type_is_str(types, literal.ty) {
        aliases.set_i32_value(&raw_memory_cell_place(literal, types.i32()), bytes);
    }
}

/// 文字列の長さと本体の初期化は引数の前提である。呼び出し元で同じ範囲への
/// 書き込みとして適用すると、別の読み出しに必要な初期化の記録を失う。
pub(super) fn is_str_input_storage(types: &TypeCtx, ty: TypeId, path: &[PlaceProjection]) -> bool {
    let resolved = types.resolve_named_type_id(types.resolve_id(ty));
    let (value_ty, path) = match types.get_ref(resolved) {
        TypeKind::Reference(target, _) => {
            let [PlaceProjection::Deref, rest @ ..] = path else { return false };
            (*target, rest)
        }
        _ => (resolved, path),
    };
    matches!(path,
        [PlaceProjection::Deref]
        | [PlaceProjection::StorageOffset(ResourceOffset::Known(DATA_OFFSET))]
    ) && type_is_str(types, value_ty)
}

fn type_is_str(types: &TypeCtx, ty: TypeId) -> bool {
    let resolved = types.resolve_named_type_id(types.resolve_id(ty));
    matches!(types.get_ref(resolved), TypeKind::Str) || resolved == types.str()
}

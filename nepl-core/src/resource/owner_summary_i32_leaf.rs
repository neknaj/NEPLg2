use alloc::vec::Vec;

use crate::types::TypeCtx;

use super::model::{Place, PlaceProjection};
use super::owner_summary_i32_condition_leaf::i32_leaf_places_for_conditions;
use super::owner_summary_leaf::OwnerLeafPlace;
use super::owner_summary_raw_i32_leaf::raw_i32_owner_leaf_places_for_summary;

pub(super) fn i32_leaf_places(types: &TypeCtx, base: &Place) -> Vec<OwnerLeafPlace> {
    i32_leaf_places_for_conditions(types, base)
}

pub(super) fn raw_i32_owner_leaf_places(types: &TypeCtx, base: &Place) -> Vec<OwnerLeafPlace> {
    raw_i32_owner_leaf_places_for_summary(types, base)
}

/// 裸の i32 と列挙型のペイロードを直接経由する i32 はアドレスを運び得る。
/// 列挙型で包んでも Copy 構造体内の数値フィールドの意味は変化しない。
/// フィールドを持つ各階層で、アドレスを表す型と通常の数値を区別する。
pub(super) fn can_carry_raw_owner(
    types: &TypeCtx,
    base: &Place,
    suffix: &[PlaceProjection],
) -> bool {
    let Some(last_field) = suffix.iter().rposition(|p| {
        matches!(
            p,
            PlaceProjection::Field { .. } | PlaceProjection::TupleField { .. }
        )
    }) else {
        return true;
    };
    let mut ty = base.ty;
    for (depth, projection) in suffix[..=last_field].iter().enumerate() {
        if types.is_copy(ty)
            && !crate::resource_primitives::type_is_raw_pointer(types, ty)
            && !super::owner_summary_owner_token_type::type_contains_owner_token(types, ty)
        {
            return false;
        }
        if depth == last_field {
            break;
        }
        let Some(next) = super::place_utils::projection_result_type(types, ty, projection) else {
            break;
        };
        ty = next;
    }
    true
}

/// 呼び出し先が移動を記録したアドレスを、戻り値の型と照合する。
/// Copy 構造体の数値フィールドは、演算結果やカウンタを格納する値として扱う。
pub(super) fn matches_raw_owner_return(
    types: &TypeCtx,
    output: &Place,
    projection: &super::summary::OwnerProjectionReturnSummary,
    raw_leaves: &mut Option<Vec<OwnerLeafPlace>>,
) -> bool {
    use PlaceProjection::{Deref, StorageOffset};

    if !matches!(types.get_ref(types.resolve_id(projection.ty)), crate::types::TypeKind::I32) {
        return false;
    }
    // raw 領域内に別の所有者を格納した場合は、アドレスの位置までを型と照合する。
    // オフセットと参照先は移動元を区別するため、要約の射影に保持する。
    let prefix = match projection.suffix.as_slice() {
        [prefix @ .., StorageOffset(_), Deref] | [prefix @ .., Deref] => prefix,
        suffix => suffix,
    };
    if !can_carry_raw_owner(types, output, prefix) {
        return false;
    }
    raw_leaves
        .get_or_insert_with(|| raw_i32_owner_leaf_places(types, output))
        .iter()
        .any(|leaf| leaf.suffix == prefix)
}

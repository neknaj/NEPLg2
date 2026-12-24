use crate::layout::storage_size_bytes;
use crate::types::{TypeCtx, TypeId};

use super::model::{Place, PlaceProjection, ResourceOffset};
use super::type_var::type_contains_unbound_var;

/// 同じ基点からのバイト位置を比較できるとき、二つのアクセスの重なりを判定する。
/// 確保領域全体の解放では先頭からの距離にかかわらず全要素を失効させる。
pub(super) fn cell_overlaps_access(
    cell: &Place,
    address: &Place,
    access_ty: TypeId,
    types: &TypeCtx,
) -> Option<bool> {
    if cell.root != address.root {
        return Some(false);
    }
    let (PlaceProjection::Deref, path) = cell.projections.split_last()? else {
        return None;
    };
    let (left, start) = position(path)?;
    let (right, other) = position(&address.projections)?;
    if left != right {
        return None;
    }
    if start == other {
        return Some(true);
    }
    // 先に始まる値の末尾が、後に始まる値の先頭を越えるかを調べる。
    // 差を取ると、位置と幅の加算によるオーバーフローを避けられる。
    let earlier_ty = if start < other { cell.ty } else { access_ty };
    if type_contains_unbound_var(types, earlier_ty) {
        return None;
    }
    let size = storage_size_bytes(types, earlier_ty);
    (size != 0).then(|| start.abs_diff(other) < size)
}

fn position(mut path: &[PlaceProjection]) -> Option<(&[PlaceProjection], usize)> {
    let mut distance = 0usize;
    while let Some((PlaceProjection::StorageOffset(offset), base)) = path.split_last() {
        let ResourceOffset::Known(value) = offset else {
            return None;
        };
        distance = distance.checked_add(*value)?;
        path = base;
    }
    Some((path, distance))
}

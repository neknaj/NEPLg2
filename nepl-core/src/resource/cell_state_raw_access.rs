use crate::layout::storage_size_bytes;
use crate::types::{TypeCtx, TypeId};

use super::model::{Place, PlaceProjection, PlaceRoot, ResourceOffset};
use super::type_var::type_contains_unbound_var;

pub(super) fn has_symbolic_offset(place: &Place) -> bool {
    place.projections.iter().any(|step| {
        matches!(
            step,
            PlaceProjection::StorageOffset(offset)
                if !matches!(offset, ResourceOffset::Known(_) | ResourceOffset::Unknown)
        )
    })
}

/// 同じ記号の変位は再利用できる。変位が不明な場合は、二つの式で
/// 同じ表現を持っていても、同じ位置を指す保証がない。
pub(super) fn address_is_identifiable(place: &Place) -> bool {
    !matches!(place.root, PlaceRoot::Unknown)
        && place.projections.iter().all(|step| match step {
            PlaceProjection::StorageOffset(ResourceOffset::Unknown) => false,
            PlaceProjection::StorageOffset(
                ResourceOffset::Symbolic { place }
                | ResourceOffset::ScaledSymbolic { place, .. }
                | ResourceOffset::Offset { place, .. }
                | ResourceOffset::ScaledOffset { place, .. },
            ) => address_is_identifiable(place),
            _ => true,
        })
}

/// 初期化を伝播するには、起点と各射影が一致する必要がある。
/// 変位ゼロは省略可能である。残りの射影は呼び出し側で検査する。
pub(super) fn exact_address_suffix<'a>(
    place: &'a Place,
    prefix: &Place,
) -> Option<&'a [PlaceProjection]> {
    if place.root != prefix.root || !address_is_identifiable(prefix) {
        return None;
    }
    let zero = PlaceProjection::StorageOffset(ResourceOffset::Known(0));
    let mut path = place.projections.as_slice();
    for step in &prefix.projections {
        if step == &zero {
            continue;
        }
        while path.first() == Some(&zero) {
            path = &path[1..];
        }
        let (next, rest) = path.split_first()?;
        if next != step {
            return None;
        }
        path = rest;
    }
    while path.first() == Some(&zero) {
        path = &path[1..];
    }
    Some(path)
}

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

/// 間接参照をたどった先のセルについても、読み出しと同じ領域内の
/// 最初の参照を調べる。参照の格納位置が読み出しの終端以降なら、
/// その先の型やアクセス幅に依存せず、両者の格納区間は重ならない。
pub(super) fn storage_path_overlaps_access(
    cell: &Place,
    address: &Place,
    access_ty: TypeId,
    types: &TypeCtx,
) -> Option<bool> {
    if let Some(overlap) = cell_overlaps_access(cell, address, access_ty, types) {
        return Some(overlap);
    }
    let (base, start) = position(&address.projections)?;
    let rest = cell.projections.strip_prefix(base)?;
    let deref = rest.iter().position(|p| matches!(p, PlaceProjection::Deref))?;
    let (prefix, first) = position(&rest[..deref])?;
    if !prefix.is_empty() || first <= start || type_contains_unbound_var(types, access_ty) {
        return None;
    }
    let width = storage_size_bytes(types, access_ty);
    (width != 0 && first - start >= width).then_some(false)
}

pub(super) fn position(mut path: &[PlaceProjection]) -> Option<(&[PlaceProjection], usize)> {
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

/// バイト位置を二段階で指定したセルと、和を直接指定したセルを同じ位置として扱う。
pub(super) fn normalize_cell_address(mut place: Place) -> Place {
    let Some((PlaceProjection::Deref, address)) = place.projections.split_last() else {
        return place;
    };
    let Some((base, offset)) = position(address) else {
        return place;
    };
    if address.len() - base.len() > 1 {
        place.projections.truncate(base.len());
        if offset != 0 {
            place
                .projections
                .push(PlaceProjection::StorageOffset(ResourceOffset::Known(
                    offset,
                )));
        }
        place.projections.push(PlaceProjection::Deref);
    }
    place
}

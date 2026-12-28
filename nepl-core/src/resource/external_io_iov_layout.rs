extern crate alloc;

use alloc::vec::Vec;

use crate::types::TypeId;

use super::cell_state::raw_cell_suffix_after_address;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, PlaceProjection, ResourceOffset};
use super::place_utils::{push_unique_place, raw_memory_cell_place};

pub(super) const IOVEC_BYTES: u32 = 8;

/// Preview 1 の配列長は wasm32 の size である。i32 の全ビットを符号なしで読む。
pub(super) fn iov_array_len(raw_aliases: &RawCellAddressAliases, count: &Place) -> Option<u32> {
    raw_aliases.i32_value(count).map(|n| n as u32)
}

/// 1 件の iovec はアドレスと長さの 2 セルからなる。既知の配列長で
/// 候補を制限し、配列内に記録のない要素がある場合は先頭の欠落も検査する。
pub(super) fn iov_buffer_pointer_cells(
    raw_aliases: &RawCellAddressAliases,
    iovs: &Place,
    iov_count: &Place,
    raw_ty: TypeId,
) -> Vec<Place> {
    let count = iov_array_len(raw_aliases, iov_count).map(|n| n as usize);
    if count == Some(0) {
        return Vec::new();
    }
    let mut cells = Vec::new();
    let iov_aliases = raw_aliases.aliases_for(iovs);
    let tracked = raw_aliases.tracked_places();
    // 欠落の最初の添字は追跡中のセル数以下である。入力値だけで領域を確保しない。
    let mut seen = alloc::vec![false; count.unwrap_or(0).min(tracked.len() + 1)];
    for place in tracked {
        if !raw_aliases.value_is_known_raw_address(&place) {
            continue;
        }
        for iov_alias in &iov_aliases {
            let Some(index) = iov_buffer_cell_index(&place, iov_alias) else {
                continue;
            };
            if count.is_some_and(|n| index >= n) {
                continue;
            }
            if let Some(entry) = seen.get_mut(index) {
                *entry = true;
            }
            push_unique_place(&mut cells, &place);
            break;
        }
    }
    if let Some(index) = seen.iter().position(|present| !*present) {
        let mut address = iovs.clone();
        add_static_offset(&mut address, index * IOVEC_BYTES as usize);
        push_unique_place(&mut cells, &raw_memory_cell_place(&address, raw_ty));
    } else if cells.is_empty() {
        // 個数未確定の引数は呼び出し側で配列の範囲を具体化する。
        push_unique_place(&mut cells, &raw_memory_cell_place(iovs, raw_ty));
    }
    cells
}

pub(super) fn iov_length_cell(buffer_cell: &Place, raw_ty: TypeId) -> Option<Place> {
    let mut address = raw_cell_address(buffer_cell, raw_ty)?;
    add_static_offset(&mut address, 4);
    Some(raw_memory_cell_place(&address, raw_ty))
}

pub(super) fn raw_cell_is_under_any_address(cell: &Place, addresses: &[Place]) -> bool {
    addresses
        .iter()
        .any(|address| raw_cell_suffix_after_address(cell, address).is_some())
}

fn iov_buffer_cell_index(cell: &Place, iovs: &Place) -> Option<usize> {
    let offset = if let Some(suffix) = raw_cell_suffix_after_address(cell, iovs) {
        iov_buffer_cell_suffix_offset(&suffix)?
    } else {
        // 配列自体が領域の途中から始まる場合、両アドレスの既知の差を使う。
        let Some(PlaceProjection::StorageOffset(ResourceOffset::Known(start))) =
            iovs.projections.last()
        else {
            return None;
        };
        let mut base = iovs.clone();
        base.projections.pop();
        let suffix = raw_cell_suffix_after_address(cell, &base)?;
        iov_buffer_cell_suffix_offset(&suffix)?.checked_sub(*start)?
    };
    let stride = IOVEC_BYTES as usize;
    (offset % stride == 0).then_some(offset / stride)
}

fn iov_buffer_cell_suffix_offset(suffix: &[PlaceProjection]) -> Option<usize> {
    match suffix {
        [PlaceProjection::Deref] => Some(0),
        [PlaceProjection::StorageOffset(ResourceOffset::Known(bytes)), PlaceProjection::Deref] => {
            Some(*bytes)
        }
        _ => None,
    }
}

fn raw_cell_address(cell: &Place, raw_ty: TypeId) -> Option<Place> {
    let Some(PlaceProjection::Deref) = cell.projections.last() else {
        return None;
    };
    let mut address = cell.clone();
    address.projections.pop();
    address.ty = raw_ty;
    Some(address)
}

/// 記号的な基底からの距離も保持する。長さのセルと次の要素のポインタを
/// 同じアドレスに統合すると、初期化と領域長の証明が別のセルに及ぶ。
fn add_static_offset(place: &mut Place, bytes: usize) {
    if bytes == 0 {
        return;
    }
    if let Some(PlaceProjection::StorageOffset(ResourceOffset::Known(existing))) =
        place.projections.last_mut()
    {
        if let Some(sum) = existing.checked_add(bytes) {
            *existing = sum;
            return;
        }
    }
    place
        .projections
        .push(PlaceProjection::StorageOffset(ResourceOffset::Known(bytes)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::TypeCtx;
    use alloc::boxed::Box;

    #[test]
    fn iovec_fields_and_adjacent_descriptors_remain_distinct_at_an_offset_base() {
        let types = TypeCtx::new();
        let ty = types.i32();
        let index = Place::local("index".into(), ty);
        for offset in [
            ResourceOffset::Symbolic { place: Box::new(index.clone()) },
            ResourceOffset::ScaledSymbolic { place: Box::new(index), scale: 8 },
            ResourceOffset::Unknown,
            ResourceOffset::Known(12),
            ResourceOffset::Known(usize::MAX),
        ] {
            let base = Place::local("array".into(), ty)
                .with_projection(PlaceProjection::StorageOffset(offset), ty);
            let ptr = raw_memory_cell_place(&base, ty);
            let len = iov_length_cell(&ptr, ty).unwrap();
            let mut next = base.clone();
            add_static_offset(&mut next, IOVEC_BYTES as usize);
            let next_ptr = raw_memory_cell_place(&next, ty);
            let next_len = iov_length_cell(&next_ptr, ty).unwrap();

            assert_ne!(ptr, len);
            assert_ne!(len, next_len);
            assert_eq!(iov_buffer_cell_index(&ptr, &base), Some(0));
            assert_eq!(iov_buffer_cell_index(&len, &base), None);
            assert_eq!(iov_buffer_cell_index(&next_ptr, &base), Some(1));
            assert_eq!(iov_buffer_cell_index(&next_len, &base), None);
        }
    }
}

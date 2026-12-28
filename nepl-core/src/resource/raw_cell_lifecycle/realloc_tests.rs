use alloc::string::String;

use super::*;
use crate::resource::model::{CellState, PlaceProjection, ResourceOffset};

fn offset(base: &Place, bytes: usize) -> Place {
    base.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(bytes)),
        base.ty,
    )
}

fn relocate(
    cells: &mut CellTable,
    types: &TypeCtx,
    source: &Place,
    result: &Place,
    bytes: Option<i32>,
) {
    let count = bytes.map(|n| Place::i32_constant(n, types.i32()));
    cells.apply_raw_cell_lifecycle_event(
        RawCellLifecycleEvent::ReallocSuccessTransfer {
            source,
            result,
            count: count.as_ref(),
            collection_managed_non_copy_cells: &[],
        },
        &mut RawCellAddressAliases::default(),
        types,
    );
}

#[test]
fn raw_realloc_does_not_restore_truncated_copy_cells() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    let ty = types.i32();
    types.register_copy_impl_target(ty);
    let source = Place::local(String::from("source"), ty);
    let small = Place::local(String::from("small"), ty);
    let grown = Place::local(String::from("grown"), ty);

    for (copied, retained) in [(Some(6), true), (Some(3), false), (None, false)] {
        let mut cells = CellTable::default();
        cells.mark_owned_raw_storage_root(&source);
        cells.mark_initialized(&raw_memory_cell_place(&source, ty));
        cells.mark_initialized(&raw_memory_cell_place(&offset(&source, 4), ty));
        relocate(&mut cells, &types, &source, &small, copied);
        relocate(&mut cells, &types, &small, &grown, Some(8));
        assert!(!cells.owns_raw_storage_under(&source));
        assert!(!cells.owns_raw_storage_under(&small));
        assert!(cells.owns_raw_storage_under(&grown));
        let initialized = |address: &Place| {
            let place = raw_memory_cell_place(address, ty);
            cells.entries().iter().any(|entry| {
                entry.place == place && entry.state == CellState::Initialized(ty)
            })
        };
        assert_eq!(initialized(&grown), retained);
        assert!(!initialized(&offset(&grown, 4)));
    }
}

#[test]
fn raw_realloc_intersects_ranges_with_the_copied_prefix() {
    use InitializedRawRangeUnit::{Bytes, Elements};

    let types = TypeCtx::new();
    let ty = types.i32();
    let source = Place::local(String::from("source"), ty);
    let small = Place::local(String::from("small"), ty);
    let grown = Place::local(String::from("grown"), ty);
    for (unit, start, bytes, expected) in [
        (Bytes, 0, Some(2), Some(2)),
        (Bytes, 1, Some(3), Some(2)),
        (Bytes, 2, Some(2), None),
        (Bytes, 0, None, None),
        (Elements { stride: 4 }, 0, Some(6), Some(1)),
        (Elements { stride: 4 }, 0, Some(3), None),
    ] {
        let from = |base: &Place| {
            if start == 0 { base.clone() } else { offset(base, start) }
        };
        let mut cells = CellTable::default();
        cells.mark_owned_raw_storage_root(&source);
        cells.mark_initialized_raw_byte_range(
            &from(&source), &Place::i32_constant(4, ty), unit, ty,
        );
        relocate(&mut cells, &types, &source, &small, bytes);
        relocate(&mut cells, &types, &small, &grown, Some(16));
        let ranges = cells.initialized_raw_byte_ranges();
        if let Some(n) = expected {
            assert_eq!(ranges.len(), 1);
            assert_eq!(ranges[0].address(), &from(&grown));
            assert_eq!(ranges[0].count(), &Place::i32_constant(n, ty));
            assert_eq!(ranges[0].unit(), unit);
        } else {
            assert!(ranges.is_empty(), "{ranges:?}");
        }
    }
}

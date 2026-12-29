use super::*;
use alloc::vec;
use crate::resource::initialized_summary_param_cells::collect_param_initialized_raw_cells;
use crate::resource::model::{ResourceId, ResourceOffset};
use crate::resource::place_utils::raw_memory_cell_place;

#[test]
fn initialized_storage_excludes_values_and_consumed_cells() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let address = Place::local("data".into(), ty);
    let mut cells = CellTable::default();
    let mut aliases = RawCellAddressAliases::default();
    aliases.mark(&address);
    cells.mark_initialized(&address);
    for id in 0..16 {
        let value = Place::temporary(ResourceId(id), ty);
        aliases.copy_explicit_raw_address_alias(&address, &value);
        cells.mark_initialized(&value);
    }
    let cell = raw_memory_cell_place(&address, ty);
    cells.set_state(&cell, CellState::Moved);
    assert_eq!(initialized_raw_cells(&cells, &aliases).count(), 0);
    cells.mark_initialized(&cell);
    let mut candidates = initialized_raw_cells(&cells, &aliases);
    let (location, locations, pointer) = candidates.next().unwrap();
    assert_eq!(location, &cell);
    assert_eq!(locations.len(), 17);
    assert!(!pointer);
    assert!(candidates.next().is_none());
}

#[test]
fn parameter_order_and_reference_identity_survive_alias_projection() {
    use crate::resource::initialized_summary::RawCellInitializationParamCell;
    use crate::resource::summary_projection::SummaryProjection::{Deref, StorageOffset};
    let types = TypeCtx::new();
    let ty = types.i32();
    let local = |name: &str| ResourceLocal {
        name: name.into(),
        place: Place::local(name.into(), ty),
        ty,
        mutable: false,
    };
    let params = [local("first"), local("second")];
    let first = &params[0].place;
    let second = &params[1].place;
    let copy = Place::local("copy".into(), ty);
    let mut aliases = RawCellAddressAliases::default();
    aliases.copy_explicit_raw_address_alias(first, &copy);
    aliases.mark(&raw_memory_cell_place(first, ty));
    let mut cells = CellTable::default();
    cells.mark_initialized(&raw_memory_cell_place(second, ty));
    let offset = |value| copy.clone().with_projection(
        PlaceProjection::StorageOffset(value), ty,
    );
    cells.mark_initialized(&raw_memory_cell_place(&offset(ResourceOffset::Known(4)), ty));
    cells.mark_initialized(&raw_memory_cell_place(&offset(ResourceOffset::Unknown), ty));
    cells.mark_initialized(&raw_memory_cell_place(&copy, ty));
    cells.mark_initialized(&raw_memory_cell_place(first, ty));

    let mut writes = Vec::new();
    let mut returned = Vec::new();
    collect_param_initialized_raw_cells(&mut writes, &types, &cells, &aliases, &params);
    collect_return_initialized_raw_cells(&mut returned, &types, &params, &cells, &aliases, first);
    let at_four = vec![StorageOffset(SummaryOffset::Known(4)), Deref];
    let write = |param_index, suffix, holds_raw_address| RawCellInitializationParamCell {
        param_index, suffix, ty, holds_raw_address,
    };
    assert_eq!(writes, vec![
        write(0, at_four.clone(), false),
        write(0, vec![Deref], true),
        write(1, vec![Deref], false),
    ]);
    assert_eq!(returned, vec![
        RawCellInitializationReturnCell { suffix: at_four, ty, holds_raw_address: false },
        RawCellInitializationReturnCell { suffix: vec![Deref], ty, holds_raw_address: true },
    ]);
}

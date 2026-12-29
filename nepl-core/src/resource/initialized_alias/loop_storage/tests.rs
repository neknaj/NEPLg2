use super::*;
use crate::resource::model::ResourceOffset;
use crate::types::TypeCtx;

fn offset(base: &Place, amount: usize) -> Place {
    base.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(amount)),
        base.ty,
    )
}

#[test]
fn projecting_a_loop_preserves_the_view_of_both_the_base_and_its_offset() {
    let ty = TypeCtx::new().i32();
    let base = Place::local("storage".into(), ty);
    let view = Place::local("view".into(), ty);
    let shifted = offset(&base, 1);
    let mut cells = CellTable::default();
    cells.mark_owned_raw_storage_root(&base);
    let mut direct = RawCellAddressAliases::default();
    direct.mark(&base);
    let mut displaced = direct.clone();
    direct.copy_explicit_raw_address_alias(&base, &view);
    displaced.attach_offset_view(&shifted, &view);
    for paths in [[&direct, &displaced], [&displaced, &direct]] {
        let mut aliases = RawCellAddressAliases::merge_initialized_path_refs(&paths);
        assert!(aliases.conditional_aliases_for(&shifted).contains(&view));
        aliases.project_loop_storage(&cells);
        for address in [&base, &shifted] {
            assert!(aliases.conditional_aliases_for(address).contains(&view));
            assert!(aliases.conditional_aliases_for(&view).contains(address));
            assert!(!aliases.aliases_for(address).contains(&view));
        }
    }
}

#[test]
fn projecting_a_loop_discards_only_untracked_numeric_offsets() {
    let ty = TypeCtx::new().i32();
    let index = Place::local("index".into(), ty);
    let target = Place::local("cursor".into(), ty);
    let next = offset(&index, 1);
    let mut path = RawCellAddressAliases::default();
    path.record_raw_address_view_origin(&next, &target);
    let merged =
        RawCellAddressAliases::merge_initialized_paths(&[path, RawCellAddressAliases::default()]);
    assert!(merged.conditional_aliases_for(&target).contains(&next));
    let mut numeric = merged.clone();
    numeric.project_loop_storage(&CellTable::default());
    assert!(numeric.conditional_aliases_for(&target).is_empty());
    let mut cells = CellTable::default();
    cells.mark_owned_raw_storage_root(&index);
    let mut storage = merged;
    storage.project_loop_storage(&cells);
    assert!(storage.conditional_aliases_for(&target).contains(&next));
    assert!(!storage.aliases_for(&target).contains(&next));
    let other = Place::local("other".into(), ty);
    storage.copy_alias_if_tracked(&target, &other);
    storage.copy_alias_if_tracked(&Place::local("number".into(), ty), &target);
    storage.project_loop_storage(&cells);
    assert!(!storage.possible_aliases_for(&target).contains(&next));
    assert!(storage.conditional_aliases_for(&other).contains(&next));
}

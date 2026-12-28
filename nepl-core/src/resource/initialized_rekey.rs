use super::cell_state::CellTable;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, PlaceProjection};

#[derive(Clone, Copy, PartialEq, Eq)]
enum AddressCopy {
    Tracked,
    PreferTarget,
    Explicit,
    ComputedOffset,
}

impl ResourceCheckEngine<'_> {
    pub(super) fn copy_raw_alias_and_rekey_cells(
        &self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        source: &Place,
        target: &Place,
    ) {
        self.copy_raw_alias_and_rekey_cells_with_mode(
            cells,
            raw_aliases,
            source,
            target,
            AddressCopy::Tracked,
        );
    }

    pub(super) fn copy_raw_alias_and_rekey_cells_preferring_target(
        &self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        source: &Place,
        target: &Place,
    ) {
        self.copy_raw_alias_and_rekey_cells_with_mode(
            cells,
            raw_aliases,
            source,
            target,
            AddressCopy::PreferTarget,
        );
    }

    pub(super) fn copy_raw_address_alias_and_rekey_cells(
        &self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        source: &Place,
        target: &Place,
    ) {
        self.copy_raw_alias_and_rekey_cells_with_mode(
            cells,
            raw_aliases,
            source,
            target,
            AddressCopy::Explicit,
        );
    }

    pub(super) fn attach_offset_view_and_rekey_cells(
        &self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        source: &Place,
        target: &Place,
    ) {
        self.copy_raw_alias_and_rekey_cells_with_mode(
            cells,
            raw_aliases,
            source,
            target,
            AddressCopy::ComputedOffset,
        );
    }

    /// 直接の移動と集約値への格納に共通する所有領域の移動を反映する。
    /// 借用先のセルとコレクションが管理する要素には個別の規則を適用する。
    pub(super) fn rekey_owned_raw_cells(
        &self,
        cells: &mut CellTable,
        source: &Place,
        target: &Place,
    ) {
        if !place_has_deref(target)
            && !place_has_deref(source)
            && !self.types.is_copy(source.ty)
            && !super::collection_slot_owner_carrier::type_carries_collection_slot_owner(
                self.types, target.ty,
            )
            && self.types.same_type(source.ty, target.ty)
            && super::owner_summary_owner_token_type::type_contains_owner_token(
                self.types, source.ty,
            )
        {
            cells.rekey_raw_cells(source, target);
        }
    }

    fn copy_raw_alias_and_rekey_cells_with_mode(
        &self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        source: &Place,
        target: &Place,
        mode: AddressCopy,
    ) {
        let moving_pointer = source != target
            && crate::resource_primitives::type_is_raw_pointer(self.types, source.ty)
            && !self.types.is_copy(source.ty)
            && matches!(
                cells.availability_state_with_types(self.types, source),
                super::model::CellState::Moved
            );
        let prefer_target = moving_pointer || mode == AddressCopy::PreferTarget;
        let force_raw_address = matches!(mode, AddressCopy::Explicit | AddressCopy::ComputedOffset);
        self.rekey_owned_raw_cells(cells, source, target);
        let source_tracks_raw_address = raw_aliases.contains_exact(source);
        let source_canonical = raw_aliases.canonicalize(source);
        let source_aliases = raw_aliases.aliases_for(source);
        let source_is_known_raw_address =
            force_raw_address || source_tracks_raw_address || source_aliases.len() > 1;
        let source_is_external_raw_storage = source_is_known_raw_address
            && source_aliases
                .iter()
                .any(|alias| cells.external_raw_storage_overlaps(alias));
        let source_is_raw_address_view = place_has_storage_offset(&source_canonical)
            || source_aliases.iter().any(place_has_storage_offset);
        match mode {
            AddressCopy::ComputedOffset => raw_aliases.attach_offset_view(source, target),
            AddressCopy::Explicit => raw_aliases.copy_explicit_raw_address_alias(source, target),
            AddressCopy::Tracked | AddressCopy::PreferTarget => {
                raw_aliases.copy_alias_if_tracked(source, target);
            }
        }
        if !place_has_deref(target)
            && !place_has_deref(source)
            && crate::resource_primitives::type_is_owner_token(self.types, target.ty)
            && !super::collection_slot_owner_carrier::type_carries_collection_slot_owner(
                self.types, target.ty,
            )
            && self.types.same_type(source.ty, target.ty)
        {
            let raw = super::compiler_memory_place::region_token_raw_field_place(
                self.types,
                target,
                self.types.i32(),
            );
            // 一時値の出自を移動前の所有者まで遡ると、セルを移した後の
            // ポインタも以前の格納先を指す。整数の値は保ったまま基底を更新する。
            raw_aliases.clear_raw_address_metadata(target);
            raw_aliases.mark(&raw);
        }
        if mode != AddressCopy::ComputedOffset && target.ty == self.types.i32() && place_has_deref(source) {
            raw_aliases.copy_scalar_origin_from_raw_view_if_stable(source, target);
        }
        if moving_pointer {
            // 移動した値のフィールドも別名の代表候補から除く。
            // 基底の優先順位だけを変えると、後続の射影が移動元を選び直す。
            raw_aliases.clear_raw_address_metadata(source);
        }
        if prefer_target {
            raw_aliases.prefer_canonical(target);
        }
        let target_canonical = raw_aliases.canonicalize(target);
        if source_is_external_raw_storage {
            for alias in &source_aliases {
                cells.mark_external_raw_storage_root(alias);
            }
            cells.mark_external_raw_storage_root(target);
            cells.mark_external_raw_storage_root(&target_canonical);
        }
        if source_is_known_raw_address {
            if source_is_raw_address_view {
                return;
            }
            if prefer_target {
                for alias in &source_aliases {
                    cells.rekey_raw_cells(alias, &target_canonical);
                }
            } else {
                cells.rekey_raw_cells(&source_canonical, &target_canonical);
            }
        }
    }
}

fn place_has_storage_offset(place: &Place) -> bool {
    place
        .projections
        .iter()
        .any(|projection| matches!(projection, PlaceProjection::StorageOffset(_)))
}

fn place_has_deref(place: &Place) -> bool {
    place
        .projections
        .iter()
        .any(|projection| matches!(projection, PlaceProjection::Deref))
}

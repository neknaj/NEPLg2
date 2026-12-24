extern crate alloc;

use alloc::vec::Vec;

use crate::span::Span;

use super::drop_plan::auto_drop_candidates_for_end_scope;
use super::drop_requirement::ResourceDropRequirement;
use super::initialized_alias::RawCellAddressAliases;
use super::model::Place;
use super::owner_alias::resolve_owner_alias_place;
use super::owner_check::ResourceOwnerCheckEngine;
use super::owner_state::OwnerTable;
use super::owner_summary_leaf::owner_leaf_places;
use super::place_utils::place_suffix_after_prefix;
use super::storage_origin::StorageOriginTable;

impl ResourceOwnerCheckEngine<'_> {
    pub(super) fn scope_auto_drop_owner_obligation_places(
        &self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        storage_origins: &StorageOriginTable,
        locals: &[Place],
        result: Option<&Place>,
        span: Span,
    ) -> Vec<Place> {
        let mut drop_places = Vec::new();
        self.collect_drop_requirement_scope_places(
            owners,
            raw_aliases,
            storage_origins,
            locals,
            result,
            span,
            &mut drop_places,
        );
        // str の生存期間は処理系が管理する。参照先の所有者には影響を与えない。
        for local in locals.iter().rev() {
            for leaf in owner_leaf_places(self.types, local) {
                if self.types.resolve_id(leaf.place.ty) == self.types.str()
                    && owners.state(&leaf.place).is_some()
                {
                    self.push_owned_leaf_drop_place(
                        owners,
                        raw_aliases,
                        storage_origins,
                        result,
                        leaf.place,
                        &mut drop_places,
                    );
                }
            }
        }
        drop_places
    }

    fn collect_drop_requirement_scope_places(
        &self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        storage_origins: &StorageOriginTable,
        locals: &[Place],
        result: Option<&Place>,
        span: Span,
        drop_places: &mut Vec<Place>,
    ) {
        for candidate in auto_drop_candidates_for_end_scope(self.types, locals, span) {
            // StateOnly は移動状態の更新に限られる。解放処理が実行される値だけを消費する。
            if matches!(candidate.requirement, ResourceDropRequirement::StateOnly) {
                continue;
            }
            if scope_result_preserves_place(
                owners,
                raw_aliases,
                storage_origins,
                result,
                &candidate.place,
            ) {
                self.push_owned_leaf_drop_places(
                    owners,
                    raw_aliases,
                    storage_origins,
                    result,
                    &candidate.place,
                    drop_places,
                );
            } else {
                push_unique_drop_place(drop_places, candidate.place);
            }
        }
    }

    fn push_owned_leaf_drop_places(
        &self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        storage_origins: &StorageOriginTable,
        result: Option<&Place>,
        local: &Place,
        drop_places: &mut Vec<Place>,
    ) {
        if planned_drop_covers(drop_places, local) {
            return;
        }
        for leaf in owner_leaf_places(self.types, local) {
            self.push_owned_leaf_drop_place(
                owners,
                raw_aliases,
                storage_origins,
                result,
                leaf.place,
                drop_places,
            );
        }
    }

    fn push_owned_leaf_drop_place(
        &self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        storage_origins: &StorageOriginTable,
        result: Option<&Place>,
        place: Place,
        drop_places: &mut Vec<Place>,
    ) {
        if planned_drop_covers(drop_places, &place)
            || scope_result_preserves_place(owners, raw_aliases, storage_origins, result, &place)
            || !self.scope_leaf_has_owner_obligation(owners, raw_aliases, &place)
        {
            return;
        }
        push_unique_drop_place(drop_places, place);
    }

    fn scope_leaf_has_owner_obligation(
        &self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        place: &Place,
    ) -> bool {
        if self.has_transferable_owner(owners, raw_aliases, place)
            || !owners.live_entries_under(place).is_empty()
        {
            return true;
        }
        let resolved = resolve_owner_alias_place(owners, raw_aliases, place);
        resolved != *place && !owners.live_entries_under(&resolved).is_empty()
    }
}

fn push_unique_drop_place(drop_places: &mut Vec<Place>, place: Place) {
    if !drop_places.iter().any(|existing| existing == &place) {
        drop_places.push(place);
    }
}

fn planned_drop_covers(drop_places: &[Place], place: &Place) -> bool {
    drop_places.iter().any(|drop_place| {
        place == drop_place || place_suffix_after_prefix(place, drop_place).is_some()
    })
}

fn scope_result_preserves_place(
    owners: &OwnerTable,
    raw_aliases: &RawCellAddressAliases,
    storage_origins: &StorageOriginTable,
    result: Option<&Place>,
    place: &Place,
) -> bool {
    let Some(result) = result else {
        return false;
    };
    if places_overlap_result(place, result) {
        return true;
    }
    let resolved = resolve_owner_alias_place(owners, raw_aliases, place);
    if places_overlap_result(&resolved, result) {
        return true;
    }
    storage_origins.has_origin_source_under(result, place)
        || raw_aliases
            .aliases_for(place)
            .iter()
            .any(|alias| places_overlap_result(alias, result))
}

fn places_overlap_result(place: &Place, result: &Place) -> bool {
    place == result
        || place_suffix_after_prefix(place, result).is_some()
        || place_suffix_after_prefix(result, place).is_some()
}

use crate::types::{TypeId, TypeKind};

use super::initialized_alias::RawCellAddressAliases;
use super::model::{OwnerState, Place, PlaceProjection, RawAddressViewKind, ResourceOffset};
use super::owner_check::ResourceOwnerCheckEngine;
pub(super) use super::owner_raw_view_table::RawAddressViewTable;
use super::owner_state::OwnerTable;
use super::owner_summary_raw_transfer::{raw_owner_alias_transfer_kind, RawOwnerAliasTransferKind};
use super::place_utils::{place_suffix_after_prefix, raw_address_view_candidate_bases};
use super::storage_origin::StorageOriginTable;

impl ResourceOwnerCheckEngine<'_> {
    pub(super) fn apply_raw_address_view(
        &self,
        owners: &OwnerTable,
        raw_aliases: &mut RawCellAddressAliases,
        raw_views: &mut RawAddressViewTable,
        storage_origins: &mut StorageOriginTable,
        source: &Place,
        target: &Place,
        kind: RawAddressViewKind,
    ) {
        let source_is_known =
            self.raw_address_view_source_is_known(owners, raw_aliases, storage_origins, source);
        if source_is_known {
            raw_aliases.copy_explicit_raw_address_alias(source, target);
            storage_origins.copy_origin(source, target);
        } else {
            raw_aliases.clear_raw_address_facts(target);
            storage_origins.clear(target);
            // 整数の加算はカウンタの更新にも使われる。格納先の確定に必要な
            // 引数フィールドと定数オフセットだけを、整数の由来として保持する。
            if kind == RawAddressViewKind::Offset {
                if let Some(origin) = self.parameter_field_origin(raw_aliases, source) {
                    raw_aliases.record_scalar_projection(target, &origin);
                }
            }
        }
        match raw_owner_alias_transfer_kind(raw_views, source, kind) {
            RawOwnerAliasTransferKind::NonOwningProjection => {
                raw_views.mark_non_owning_projection(target);
            }
            RawOwnerAliasTransferKind::NonOwning => raw_views.mark_non_owning(target),
            RawOwnerAliasTransferKind::OwnerAlias if source_is_known => raw_views.mark(target),
            RawOwnerAliasTransferKind::OwnerAlias => raw_views.clear(target),
        }
    }

    /// 不変の値引数から取り出した整数と、その値からの定数オフセットを扱う。
    /// 間接参照や変化し得る添字を経た値は、同一の格納先を証明できない。
    fn parameter_field_origin(
        &self,
        raw_aliases: &RawCellAddressAliases,
        source: &Place,
    ) -> Option<Place> {
        if self.params.is_empty() || self.types.resolve_id(source.ty) != self.types.i32() {
            return None;
        }
        let origin = raw_aliases.stable_scalar_origin(source);
        let suffix = self
            .params
            .iter()
            .filter(|param| !param.mutable)
            .find_map(|param| origin.suffix_after(&param.place))?;
        let mut fields = false;
        for projection in suffix {
            match projection {
                PlaceProjection::Field { .. } | PlaceProjection::TupleField { .. } => fields = true,
                PlaceProjection::EnumPayload { .. } => {}
                PlaceProjection::StorageOffset(ResourceOffset::Known(_)) if fields => {}
                _ => return None,
            }
        }
        fields.then_some(origin)
    }

    /// load と store のアドレス引数に限り、由来を格納先へ対応付ける。
    /// 既知のアドレスには既存の所有者と同じ正規化規則を適用する。
    pub(super) fn owner_cell_address(
        &self,
        raw_aliases: &RawCellAddressAliases,
        address: &Place,
    ) -> Place {
        let canonical = raw_aliases.canonicalize_owner_cell_address(address);
        if canonical != *address || raw_aliases.contains_exact(address) {
            return canonical;
        }
        self.parameter_field_origin(raw_aliases, address)
            .unwrap_or(canonical)
    }

    pub(super) fn raw_address_view_source_is_known(
        &self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        storage_origins: &StorageOriginTable,
        source: &Place,
    ) -> bool {
        raw_aliases.raw_address_view_source_is_known(source)
            // Parameter projections are not local owners, but they are stable provenance roots
            // for deferred host-memory requirements in function summaries.
            || self
                .params
                .iter()
                .any(|param| place_suffix_after_prefix(source, &param.place).is_some())
            || raw_address_view_candidate_bases(source)
                .iter()
                .map(|base| raw_aliases.canonicalize(base))
                .any(|base| {
                    owners.has_tracked_state_under(&base) || storage_origins.origin(&base).is_some()
                })
    }

    pub(super) fn raw_memory_load_is_non_owning_raw_address_view(
        &self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        cell: &Place,
        output_ty: TypeId,
    ) -> bool {
        matches!(
            self.types.get_ref(self.types.resolve_id(output_ty)),
            TypeKind::I32
        ) && (raw_aliases.contains_marked_alias(cell)
            || raw_aliases.aliases_for(cell).iter().any(|alias| {
                matches!(
                    owners.state(alias),
                    Some(OwnerState::Live { .. } | OwnerState::MaybeFreed { .. })
                )
            }))
    }

    pub(super) fn raw_store_value_is_non_owning_raw_address_view(
        &self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        raw_views: &RawAddressViewTable,
        value: &Place,
    ) -> bool {
        self.place_is_non_owning_raw_address_view(owners, raw_aliases, raw_views, value)
    }

    pub(super) fn initializer_is_non_owning_raw_alias_view(
        &self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        source: &Place,
        target: &Place,
    ) -> bool {
        if !matches!(
            self.types.get_ref(self.types.resolve_id(source.ty)),
            TypeKind::I32
        ) || !matches!(
            self.types.get_ref(self.types.resolve_id(target.ty)),
            TypeKind::I32
        ) || owners.has_transferable_owner(source)
            || owners.has_tracked_state_under(source)
        {
            return false;
        }
        raw_aliases
            .aliases_for(source)
            .iter()
            .any(|alias| alias != source)
    }
}

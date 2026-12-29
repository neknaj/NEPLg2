use super::cell_state::CellTable;
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_summary::{
    RawCellInitializationFunctionSummary, RawCellReleaseRequirementKind,
};
use super::model::{Place, PlaceProjection};
use super::owner_extent_summary::instantiate_summary_type;
use super::report::ResourceCheckOperation;

mod ordered;

impl ResourceCheckEngine<'_> {
    pub(super) fn apply_raw_cell_release_requirements(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &CollectionSlotStateTable,
        raw_aliases: &RawCellAddressAliases,
        args: &[Place],
        type_args: &[crate::types::TypeId],
        summary: &RawCellInitializationFunctionSummary,
        span: crate::span::Span,
    ) -> bool {
        let mut ok = true;
        for requirement in &summary.param_release_requirements {
            let Some(arg) = args.get(requirement.param_index) else {
                continue;
            };
            let arg = raw_aliases.canonicalize(arg);
            let address = requirement.address(
                self.types, raw_aliases, args, &summary.type_params, type_args, &arg,
            );
            let mut address = raw_aliases.canonicalize(&address);
            let mut access_ty = requirement.access_ty.map(|ty| {
                instantiate_summary_type(&summary.type_params, type_args, ty)
            });
            // 変位の和や格納幅が不明なら、異なる開始位置だけを根拠に
            // 重複を否定できない。格納先と同じ基底にある全要素を検査する。
            if requirement.kind == RawCellReleaseRequirementKind::Store
                && (super::cell_state_raw_access::position(&address.projections).is_none()
                    || access_ty.is_none_or(|ty| super::type_var::type_contains_unbound_var(self.types, ty)))
            {
                while matches!(address.projections.last(), Some(PlaceProjection::StorageOffset(_))) {
                    address.projections.pop();
                }
                access_ty = None;
            }
            let after_drops = if requirement.kind == RawCellReleaseRequirementKind::Dealloc
                && !collection_slots.entries().is_empty()
            {
                ordered::cells_before_release(
                    self, cells, collection_slots, raw_aliases, args, summary, &address, span,
                )
            } else {
                None
            };
            ok &= self.ensure_no_live_non_copy_raw_cells_at(
                after_drops.as_ref().unwrap_or(cells),
                raw_aliases,
                &address,
                access_ty,
                release_requirement_operation(requirement.kind),
                span,
            );
        }
        ok
    }
}

fn release_requirement_operation(kind: RawCellReleaseRequirementKind) -> ResourceCheckOperation {
    match kind {
        RawCellReleaseRequirementKind::Store => ResourceCheckOperation::RawMemoryStoreCell,
        RawCellReleaseRequirementKind::Dealloc => ResourceCheckOperation::RawMemoryDeallocCell,
        RawCellReleaseRequirementKind::Realloc => ResourceCheckOperation::RawMemoryReallocCell,
        RawCellReleaseRequirementKind::Fill => ResourceCheckOperation::RawMemoryFillCell,
        RawCellReleaseRequirementKind::BulkDestination => {
            ResourceCheckOperation::RawMemoryBulkDestinationCell
        }
        RawCellReleaseRequirementKind::BulkSource => {
            ResourceCheckOperation::RawMemoryBulkSourceCell
        }
    }
}

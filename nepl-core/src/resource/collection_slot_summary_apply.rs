extern crate alloc;

use alloc::vec::Vec;

use super::cell_state::CellTable;
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::collection_slot_storage_carrier::type_can_carry_collection_slot_storage;
use super::collection_slot_summary_apply_return_path::CollectionSlotReturnPathState;
use super::collection_slot_summary_model::CollectionSlotLifecycleFunctionSummary;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_variant::PendingVariantRawCellInitializations;
use super::model::{Place, ResourceCallTarget};

impl ResourceCheckEngine<'_> {
    pub(super) fn apply_call_collection_slot_lifecycle_summary(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &mut RawCellAddressAliases,
        variant_initializations: &mut PendingVariantRawCellInitializations,
        output: &Place,
        target: &ResourceCallTarget,
        args: &[Place],
        span: crate::span::Span,
    ) -> Option<Vec<CollectionSlotReturnPathState>> {
        let ResourceCallTarget::User { name, type_args, .. } = target else {
            collection_slots.clear_storage_prefix(output);
            self.clear_consumed_collection_slot_args(collection_slots, raw_aliases, args, output);
            return None;
        };
        let Some(summary) = self.collection_slot_summaries.get(name) else {
            collection_slots.clear_storage_prefix(output);
            self.clear_consumed_collection_slot_args(collection_slots, raw_aliases, args, output);
            return None;
        };
        self.apply_collection_slot_lifecycle_function_summary(
            cells,
            collection_slots,
            raw_aliases,
            variant_initializations,
            output,
            args,
            type_args,
            summary,
            span,
        )
    }

    fn apply_collection_slot_lifecycle_function_summary(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &mut RawCellAddressAliases,
        variant_initializations: &mut PendingVariantRawCellInitializations,
        output: &Place,
        args: &[Place],
        type_args: &[crate::types::TypeId],
        summary: &CollectionSlotLifecycleFunctionSummary,
        span: crate::span::Span,
    ) -> Option<Vec<CollectionSlotReturnPathState>> {
        if summary.return_paths.is_empty() {
            self.apply_collection_slot_lifecycle_summary_ops(
                cells,
                collection_slots,
                raw_aliases,
                args,
                &summary.ops,
                span,
            );
            collection_slots.clear_storage_prefix(output);
            self.apply_collection_slot_return_transfers(
                cells,
                collection_slots,
                raw_aliases,
                args,
                output,
                &summary.return_transfers,
                span,
            );
            self.apply_collection_slot_return_slots(
                collection_slots,
                raw_aliases,
                args,
                output,
                &summary.return_slots,
            );
            self.apply_collection_slot_return_ranges(
                collection_slots,
                raw_aliases,
                args,
                output,
                &summary.type_params,
                type_args,
                &summary.return_ranges,
            );
            self.clear_consumed_collection_slot_args(collection_slots, raw_aliases, args, output);
            None
        } else {
            Some(self.apply_collection_slot_return_paths(
                cells,
                collection_slots,
                raw_aliases,
                variant_initializations,
                output,
                args,
                &summary.type_params,
                type_args,
                &summary.return_paths,
                span,
            ))
        }
    }

    pub(super) fn clear_consumed_collection_slot_args(
        &self,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &RawCellAddressAliases,
        args: &[Place],
        output: &Place,
    ) {
        // 値渡しで消費した引数とその別名を除く。戻り値は同じ領域を指し得るため、
        // 呼び出しの直前に初期状態を消去し、返却経路で再構成した位置は保持する。
        for arg in args {
            if !self.types.is_copy(arg.ty)
                && type_can_carry_collection_slot_storage(self.types, arg.ty)
            {
                collection_slots.clear_storage_prefix_with_aliases(arg, raw_aliases, Some(output));
            }
        }
    }
}

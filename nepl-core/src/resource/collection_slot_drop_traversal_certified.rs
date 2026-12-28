extern crate alloc;

use alloc::collections::BTreeSet;

use crate::layout::storage_size_bytes;
use crate::span::Span;
use crate::types::TypeId;

use super::cell_state::CellTable;
use super::cell_state_raw_range_offset::NormalizedRawOffset;
use super::collection_slot_drop_proof::CollectionSlotDropProof;
use super::collection_slot_drop_traversal_range::{
    collection_slot_offset_is_definitely_outside_initialized_count,
    collection_slot_offset_is_inside_initialized_count,
};
use super::collection_slot_drop_traversal_summary_proof::{
    slot_at_initialized_end, summary_certified_drop_traversal_proof,
};
use super::collection_slot_lifecycle::{
    CollectionSlotLifecycleOp, CollectionSlotLifecycleRefutation, CollectionSlotState,
};
use super::collection_slot_state_alias::{
    place_covers_slot_with_aliases, storage_alias_covering_slot, storage_aliases_for_place,
};
use super::collection_slot_state_identity::slot_requires_range_proof;
use super::collection_slot_state_table::{
    same_initialized_range_with_aliases, CollectionSlotStateTable, CollectionSlotTableRefutation,
};
use super::collection_slot_summary_model::{
    CollectionSlotInitializedRangeDropTraversalCertificate,
    CollectionSlotInitializedRangeDropTraversalProof,
};
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, PlaceProjection};
use super::place_utils::place_suffix_after_prefix;
use super::report::ResourceCheckDiagnostic;

impl ResourceCheckEngine<'_> {
    pub(super) fn apply_certified_collection_slot_drop_traversal_slots_with_aliases(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &RawCellAddressAliases,
        storage: &Place,
        initialized_count: &Place,
        expected_ty: TypeId,
        certified_slots: &[Place],
        span: Span,
    ) {
        let storage = raw_aliases.canonicalize_owner_cell_address(storage);
        let initialized_count = raw_aliases.canonicalize_scalar(initialized_count);
        let result = self.certified_collection_slot_drop_traversal_slots_result(
            cells,
            collection_slots,
            raw_aliases,
            &storage,
            &initialized_count,
            expected_ty,
            certified_slots,
        );
        if let Err(refutation) = result {
            self.diagnostics
                .push(ResourceCheckDiagnostic::CollectionSlotRefuted {
                    function: self.function.into(),
                    target: refutation.slot,
                    reason: refutation.reason,
                    span,
                });
        }
    }

    pub(super) fn apply_certified_collection_slot_drop_traversal_range_with_aliases(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &RawCellAddressAliases,
        storage: &Place,
        initialized_count: &Place,
        expected_ty: TypeId,
        certificate: CollectionSlotInitializedRangeDropTraversalCertificate,
        span: Span,
    ) {
        let storage = raw_aliases.canonicalize_owner_cell_address(storage);
        let initialized_count = raw_aliases.canonicalize_scalar(initialized_count);
        let result = self.certified_collection_slot_drop_traversal_range_result(
            cells,
            collection_slots,
            raw_aliases,
            &storage,
            &initialized_count,
            expected_ty,
            certificate,
        );
        if let Err(refutation) = result {
            self.diagnostics
                .push(ResourceCheckDiagnostic::CollectionSlotRefuted {
                    function: self.function.into(),
                    target: refutation.slot,
                    reason: refutation.reason,
                    span,
                });
        }
    }

    fn certified_collection_slot_drop_traversal_slots_result(
        &self,
        cells: &mut CellTable,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &RawCellAddressAliases,
        storage: &Place,
        initialized_count: &Place,
        expected_ty: TypeId,
        certified_slots: &[Place],
    ) -> Result<(), CollectionSlotTableRefutation> {
        let mut committed_cells = cells.clone();
        let mut committed_slots = collection_slots.clone();
        let drop_proof = summary_certified_drop_traversal_proof(expected_ty);
        for slot in certified_slots {
            let slot = raw_aliases.canonicalize_owner_cell_address(slot);
            let storage_alias = storage_alias_covering_slot(&slot, storage, raw_aliases)
                .unwrap_or_else(|| storage.clone());
            if !place_covers_slot_with_aliases(&slot, storage, raw_aliases) {
                return Err(CollectionSlotTableRefutation {
                    slot: slot.clone(),
                    reason: CollectionSlotLifecycleRefutation::Unavailable {
                        operation: CollectionSlotLifecycleOp::DropTraversal,
                        state: committed_slots.state(&slot),
                    },
                });
            }
            let symbolic_range_slot = slot_requires_range_proof(&slot, &storage_alias);
            if !collection_slot_offset_is_inside_initialized_count(
                self.types,
                raw_aliases,
                &slot,
                &storage_alias,
                initialized_count,
                expected_ty,
            ) {
                return Err(CollectionSlotTableRefutation {
                    slot: slot.clone(),
                    reason: CollectionSlotLifecycleRefutation::RangeProofRequired {
                        operation: CollectionSlotLifecycleOp::DropTraversal,
                        slot_ty: Some(expected_ty),
                    },
                });
            }
            self.drop_collection_slot_in_traversal(
                &mut committed_cells,
                &mut committed_slots,
                raw_aliases,
                &slot,
                expected_ty,
                drop_proof,
            )?;
            if symbolic_range_slot {
                committed_slots.set_slot_state(&slot, CollectionSlotState::Uninitialized);
            }
        }
        *cells = committed_cells;
        *collection_slots = committed_slots;
        Ok(())
    }

    fn certified_collection_slot_drop_traversal_range_result(
        &self,
        cells: &mut CellTable,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &RawCellAddressAliases,
        storage: &Place,
        initialized_count: &Place,
        expected_ty: TypeId,
        certificate: CollectionSlotInitializedRangeDropTraversalCertificate,
    ) -> Result<(), CollectionSlotTableRefutation> {
        if certificate.element_stride != storage_size_bytes(self.types, expected_ty) {
            return Err(CollectionSlotTableRefutation {
                slot: storage.clone(),
                reason: CollectionSlotLifecycleRefutation::RangeProofRequired {
                    operation: CollectionSlotLifecycleOp::DropTraversal,
                    slot_ty: Some(expected_ty),
                },
            });
        }
        if matches!(certificate.drop_proof, CollectionSlotInitializedRangeDropTraversalProof::LoadedValueDrop(_)) {
            self.check_traversal_inputs(
                cells, collection_slots, raw_aliases, storage, initialized_count,
                expected_ty, certificate,
            )?;
        }
        self.collection_slot_drop_traversal_result_with_drop_proof(
            cells,
            collection_slots,
            raw_aliases,
            storage,
            initialized_count,
            expected_ty,
            match certificate.drop_proof {
                CollectionSlotInitializedRangeDropTraversalProof::StateOnly => {
                    CollectionSlotDropProof::SummaryStateOnly
                }
                CollectionSlotInitializedRangeDropTraversalProof::LoadedValueDrop(obligation) => {
                    CollectionSlotDropProof::SummaryCertified(obligation)
                }
            },
        )
    }

    /// 反復本体で各要素を破棄する証明と、呼び出し時点でそれらが全て存在する
    /// 証明を分離する。件数を入力から受け取っても、その値に比例した領域を確保しない。
    fn check_traversal_inputs(
        &self,
        cells: &CellTable,
        slots: &CollectionSlotStateTable,
        aliases: &RawCellAddressAliases,
        storage: &Place,
        initialized_count: &Place,
        expected_ty: TypeId,
        certificate: CollectionSlotInitializedRangeDropTraversalCertificate,
    ) -> Result<(), CollectionSlotTableRefutation> {
        let stride = certificate.element_stride;
        let count = aliases.i32_value(initialized_count);
        if count.is_some_and(|n| n <= 0) {
            return Ok(());
        }
        let count = count.map(|n| n as usize);
        let full_range = slots.initialized_ranges().iter().any(|range| {
            same_initialized_range_with_aliases(
                range, storage, initialized_count, expected_ty, stride, aliases,
            )
        });
        let roots = storage_aliases_for_place(storage, aliases);
        let owned = roots.iter().any(|root| cells.owns_raw_storage_under(root));
        let mut live = BTreeSet::new();
        for entry in slots.entries_covered_by_storage_with_aliases(storage, aliases) {
            let storage_alias = roots.iter()
                .find(|root| place_suffix_after_prefix(&entry.slot, root).is_some())
                .unwrap_or(storage);
            if collection_slot_offset_is_definitely_outside_initialized_count(
                self.types, aliases, &entry.slot, storage_alias, initialized_count, expected_ty,
            ) || (matches!(entry.state, CollectionSlotState::Moved(_) | CollectionSlotState::Dropped(_))
                && slot_at_initialized_end(aliases, &entry.slot, storage_alias, initialized_count, stride))
            {
                continue;
            }
            if !matches!(entry.state, CollectionSlotState::Initialized(ty) if self.types.same_type(ty, expected_ty)) {
                return Err(CollectionSlotTableRefutation {
                    slot: entry.slot,
                    reason: CollectionSlotLifecycleRefutation::Unavailable {
                        operation: CollectionSlotLifecycleOp::DropTraversal,
                        state: entry.state,
                    },
                });
            }
            if let Some(mut suffix) = place_suffix_after_prefix(&entry.slot, storage_alias) {
                if matches!(suffix.last(), Some(PlaceProjection::Deref)) {
                    suffix.pop();
                }
                if let Some(NormalizedRawOffset::Known(offset)) = NormalizedRawOffset::from_suffix(&suffix) {
                    if stride > 0 && offset % stride == 0 && count.is_some_and(|n| offset / stride < n) {
                        live.insert(offset / stride);
                    }
                }
            }
        }
        if full_range || count == Some(live.len())
            || (!owned && self.traversal_input_is_forwarded(
                slots, aliases, storage, initialized_count, expected_ty, certificate,
            ))
        {
            return Ok(());
        }
        Err(CollectionSlotTableRefutation {
            slot: storage.clone(),
            reason: CollectionSlotLifecycleRefutation::RangeProofRequired {
                operation: CollectionSlotLifecycleOp::DropTraversal,
                slot_ty: Some(expected_ty),
            },
        })
    }
}

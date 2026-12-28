use crate::types::TypeId;

use super::collection_slot_drop_proof::{CollectionSlotDropObligation, CollectionSlotDropProof};
use super::collection_slot_lifecycle::CollectionSlotLifecycleOp;
use super::collection_slot_summary_i32_operand::summary_i32_operand_for_params_with_aliases;
use super::collection_slot_summary_model::{
    CollectionSlotInitializedRangeDropTraversalCertificate,
    CollectionSlotLifecycleSummaryDropTraversalCoverage as Coverage,
    CollectionSlotLifecycleSummaryOp as Op,
};
use super::collection_slot_summary_target::summary_place_for_params_with_aliases_and_types;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, PlaceProjection, ResourceOffset};
use super::place_utils::place_suffix_after_prefix;

pub(super) fn summary_certified_drop_traversal_proof(
    expected_ty: TypeId,
) -> CollectionSlotDropProof {
    CollectionSlotDropProof::SummaryCertified(CollectionSlotDropObligation::DropLoadedValue {
        operation: CollectionSlotLifecycleOp::DropInitialized,
        value_ty: expected_ty,
    })
}

impl ResourceCheckEngine<'_> {
    /// 外部の領域について呼び出し元へ移せる事前条件は、同じ領域、件数、
    /// 要素型と破棄方法が実際の要約に記録されているものに限る。
    pub(super) fn traversal_input_is_forwarded(
        &self,
        slots: &super::collection_slot_state_table::CollectionSlotStateTable,
        aliases: &RawCellAddressAliases,
        storage: &Place,
        initialized_count: &Place,
        expected_ty: TypeId,
        certificate: CollectionSlotInitializedRangeDropTraversalCertificate,
    ) -> bool {
        let Some(summary) = self.collection_slot_summaries.get(self.function) else {
            return false;
        };
        let Some(inputs) = self.raw_init_summaries.read_inputs(self.function) else {
            return false;
        };
        let params = &inputs.function().params;
        let Some(storage) = summary_place_for_params_with_aliases_and_types(
            params, Some(self.types), aliases, storage,
        ).or_else(|| slots.transferred_storage_input(params, self.types, aliases, storage)) else {
            return false;
        };
        let Some(initialized_count) = summary_i32_operand_for_params_with_aliases(
            params, aliases, initialized_count,
        ) else {
            return false;
        };
        let required = Op::DropTraversal {
            storage,
            initialized_count,
            expected_ty,
            coverage: Coverage::ForallInitializedRange(certificate),
        };
        if summary.return_paths.is_empty() {
            contains_traversal(&summary.ops, &required)
        } else {
            summary.return_paths.iter().any(|path| contains_traversal(&path.ops, &required))
        }
    }
}

fn contains_traversal(ops: &[Op], required: &Op) -> bool {
    ops.iter().any(|op| match op {
        Op::Merge { paths } => paths.iter().any(|path| contains_traversal(path, required)),
        Op::Loop { condition_ops, body_ops, .. } => {
            contains_traversal(condition_ops, required) || contains_traversal(body_ops, required)
        }
        _ => op == required,
    })
}

/// 末尾を除去した直後の要素の添字は、新たな半開区間の終端に一致する。
/// 添字が同じ式の差分で表現される場合だけ、破棄済みの要素を範囲外とする。
pub(super) fn slot_at_initialized_end(
    aliases: &RawCellAddressAliases,
    slot: &Place,
    storage: &Place,
    count: &Place,
    stride: usize,
) -> bool {
    let Some(suffix) = place_suffix_after_prefix(slot, storage) else {
        return false;
    };
    let [PlaceProjection::StorageOffset(offset), PlaceProjection::Deref] = suffix.as_slice()
    else {
        return false;
    };
    let (index, scale, delta) = match offset {
        ResourceOffset::Symbolic { place } => (place, 1, 0),
        ResourceOffset::ScaledSymbolic { place, scale } => (place, *scale, 0),
        ResourceOffset::Offset { place, offset } => (place, 1, *offset),
        ResourceOffset::ScaledOffset { place, scale, offset } => (place, *scale, *offset),
        _ => return false,
    };
    if stride == 0 || scale != stride {
        return false;
    }
    let index = aliases.canonicalize_scalar(index);
    (delta == 0 && index == aliases.canonicalize_scalar(count))
        || aliases.i32_offset_sources(count).iter().any(|(source, difference)| {
            *difference == delta && aliases.canonicalize_scalar(source) == index
        })
}

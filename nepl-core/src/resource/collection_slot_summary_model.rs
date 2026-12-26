extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use crate::types::TypeId;

use super::collection_slot_drop_proof::CollectionSlotDropObligation;
use super::collection_slot_lifecycle::CollectionSlotLifecycleEvent;
use super::collection_slot_owner_transfer::CollectionSlotOwnerTransferObligation;
use super::collection_slot_summary_return_model::{
    CollectionSlotLifecyclePathPrecondition, CollectionSlotLifecycleReturnRange,
    CollectionSlotLifecycleReturnSlot, CollectionSlotLifecycleReturnTransfer,
};
use super::i32_scalar_return_facts::I32ScalarReturnFacts;
use super::summary_index::{FunctionSummary, SummaryIndex};
use super::summary_projection::SummaryPlace;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CollectionSlotLifecycleFunctionSummary {
    pub(super) function: String,
    pub(super) type_params: Vec<TypeId>,
    pub(super) ops: Vec<CollectionSlotLifecycleSummaryOp>,
    pub(super) return_transfers: Vec<CollectionSlotLifecycleReturnTransfer>,
    pub(super) return_slots: Vec<CollectionSlotLifecycleReturnSlot>,
    pub(super) return_ranges: Vec<CollectionSlotLifecycleReturnRange>,
    pub(super) return_paths: Vec<CollectionSlotLifecycleReturnPath>,
}

pub(super) type CollectionSlotLifecycleFunctionSummaryIndex<'a> =
    SummaryIndex<'a, CollectionSlotLifecycleFunctionSummary>;

impl FunctionSummary for CollectionSlotLifecycleFunctionSummary {
    fn function_name(&self) -> &str {
        &self.function
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CollectionSlotLifecycleSummaryOp {
    Event {
        target: CollectionSlotLifecycleSummaryPlace,
        event: CollectionSlotLifecycleEvent,
        proof: CollectionSlotLifecycleSummaryEventProof,
    },
    Relocate {
        old_storage: CollectionSlotLifecycleSummaryPlace,
        new_storage: CollectionSlotLifecycleSummaryPlace,
        proof: CollectionSlotLifecycleSummaryRelocateProof,
    },
    DropTraversal {
        storage: CollectionSlotLifecycleSummaryPlace,
        initialized_count: CollectionSlotLifecycleSummaryI32Operand,
        expected_ty: TypeId,
        coverage: CollectionSlotLifecycleSummaryDropTraversalCoverage,
    },
    TransformRange {
        source_storage: CollectionSlotLifecycleSummaryPlace,
        source_initialized_count: CollectionSlotLifecycleSummaryPlace,
        output_storage: CollectionSlotLifecycleSummaryPlace,
        output_initialized_count: CollectionSlotLifecycleSummaryPlace,
        expected_ty: TypeId,
        certificate: CollectionSlotTransformRangeCertificate,
    },
    TransformRangeSourceDrain {
        source_storage: CollectionSlotLifecycleSummaryPlace,
        source_initialized_count: CollectionSlotLifecycleSummaryPlace,
        expected_ty: TypeId,
        certificate: CollectionSlotTransformRangeCertificate,
    },
    Merge {
        paths: Vec<Vec<CollectionSlotLifecycleSummaryOp>>,
    },
    Loop {
        /// 初回の条件に `0 < bound` が必要な場合の上限。要素の初期化は保証しない。
        entry_bound: Option<CollectionSlotLifecycleSummaryPlace>,
        /// 変換ループが実行された場合に限り読み取る入力範囲。
        borrowed_prefix: Option<CollectionSlotBorrowedPrefix>,
        condition_ops: Vec<CollectionSlotLifecycleSummaryOp>,
        body_ops: Vec<CollectionSlotLifecycleSummaryOp>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CollectionSlotBorrowedPrefix {
    pub(super) storage: SummaryPlace,
    pub(super) initialized_count: SummaryPlace,
    pub(super) value_ty: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CollectionSlotLifecycleSummaryDropTraversalCoverage {
    CertifiedSlots(Vec<CollectionSlotLifecycleSummaryPlace>),
    ForallInitializedRange(CollectionSlotInitializedRangeDropTraversalCertificate),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CollectionSlotInitializedRangeDropTraversalCertificate {
    pub(super) element_stride: usize,
    pub(super) drop_proof: CollectionSlotInitializedRangeDropTraversalProof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CollectionSlotInitializedRangeDropTraversalProof {
    StateOnly,
    LoadedValueDrop(CollectionSlotDropObligation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CollectionSlotTransformRangeCertificate {
    pub(super) element_stride: usize,
    pub(super) source_move_proof: CollectionSlotTransformRangeSourceProof,
    pub(super) output_store_proof: CollectionSlotTransformRangeOutputProof,
    pub(super) discard_drop_proof: CollectionSlotTransformRangeDiscardProof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CollectionSlotTransformRangeSourceProof {
    StateOnly,
    LoadedValueMove(CollectionSlotOwnerTransferObligation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CollectionSlotTransformRangeOutputProof {
    StateOnly,
    StoredValue(CollectionSlotOwnerTransferObligation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CollectionSlotTransformRangeDiscardProof {
    NoDiscard,
    LoadedValueDrop(CollectionSlotDropObligation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CollectionSlotLifecycleSummaryEventProof {
    pub(super) owner_transfer: CollectionSlotLifecycleSummaryOwnerTransferProof,
    pub(super) slot_drop: CollectionSlotLifecycleSummaryDropProof,
    pub(super) storage_release: CollectionSlotLifecycleSummaryStorageReleaseProof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CollectionSlotLifecycleSummaryOwnerTransferProof {
    StateOnly,
    ValueFlow(CollectionSlotOwnerTransferObligation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CollectionSlotLifecycleSummaryDropProof {
    StateOnly,
    LoadedValueDrop(CollectionSlotDropObligation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CollectionSlotLifecycleSummaryStorageReleaseProof {
    StateOnly,
    RawStorageRelease,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CollectionSlotLifecycleSummaryRelocateProof {
    RawStorageRelocation,
}

pub(super) type CollectionSlotLifecycleSummaryPlace = SummaryPlace;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CollectionSlotLifecycleSummaryI32Operand {
    Place(CollectionSlotLifecycleSummaryPlace),
    Offset {
        base: CollectionSlotLifecycleSummaryPlace,
        offset: i64,
        ty: TypeId,
    },
    KnownI32 {
        value: i32,
        ty: TypeId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CollectionSlotLifecycleReturnPath {
    pub(super) return_variant: Option<String>,
    pub(super) preconditions: Vec<CollectionSlotLifecyclePathPrecondition>,
    pub(super) ops: Vec<CollectionSlotLifecycleSummaryOp>,
    pub(super) return_transfers: Vec<CollectionSlotLifecycleReturnTransfer>,
    pub(super) return_slots: Vec<CollectionSlotLifecycleReturnSlot>,
    pub(super) return_ranges: Vec<CollectionSlotLifecycleReturnRange>,
    pub(super) i32_scalar_facts: I32ScalarReturnFacts,
}

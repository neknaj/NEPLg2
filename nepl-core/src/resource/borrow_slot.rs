use alloc::vec::Vec;

use crate::layout::storage_size_bytes;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId};

use super::borrow_check::ResourceBorrowCheckEngine;
use super::borrow_state::BorrowTable;
use super::collection_slot_lifecycle::CollectionSlotLifecycleEvent;
use super::model::{
    visit_ops, BorrowState, Place, PlaceProjection, PlaceRoot, ResourceCallTarget,
    ResourceFunction, ResourceOffset, ResourceOp,
};
use super::place_utils::place_with_suffix;
use super::report::ResourceBorrowOperation;
use super::summary::BorrowTokenReturnSummaryIndex;

/// 引数から到達できるスロットの更新を表す。戻り値を持たない関数も更新し得る。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SlotWrite {
    parameter: usize,
    suffix: Vec<PlaceProjection>,
    ty: TypeId,
    operation: ResourceBorrowOperation,
}

pub(super) fn may_write_slots(
    function: &ResourceFunction,
    summaries: &BorrowTokenReturnSummaryIndex<'_>,
) -> bool {
    let mut writes = false;
    for block in &function.blocks {
        visit_ops(&block.ops, &mut |op| {
            writes |= match op {
                ResourceOp::CollectionSlotLifecycle { event, .. } => {
                    !matches!(event, CollectionSlotLifecycleEvent::BorrowRead { .. })
                }
                ResourceOp::CollectionStorageRelocate { .. }
                | ResourceOp::CollectionSlotDropTraversal { .. }
                | ResourceOp::CollectionSlotTransformRange { .. }
                | ResourceOp::IndirectCall { .. } => true,
                ResourceOp::Call {
                    target: ResourceCallTarget::User { name, .. },
                    ..
                } => summaries
                    .get(name)
                    .is_some_and(|summary| !summary.slot_writes.is_empty()),
                _ => false,
            }
        });
        if writes {
            break;
        }
    }
    writes
}

/// 一時的な参照を経由する場合も、借用元の領域とバイト範囲で比較する。
/// 片方が領域全体の操作、またはオフセットが未確定なら、重なり得る。
fn overlaps_slot(types: &TypeCtx, slot: &Place, write: &Place) -> bool {
    if slot.root != write.root {
        return false;
    }
    for (left, right) in slot.projections.iter().zip(&write.projections) {
        if let (PlaceProjection::StorageOffset(a), PlaceProjection::StorageOffset(b)) =
            (left, right)
        {
            let (ResourceOffset::Known(a), ResourceOffset::Known(b)) = (a, b) else {
                return true;
            };
            return *a < b.saturating_add(storage_size_bytes(types, write.ty))
                && *b < a.saturating_add(storage_size_bytes(types, slot.ty));
        }
        if left != right {
            return false;
        }
    }
    true
}

pub(super) fn is_slot(place: &Place) -> bool {
    place
        .projections
        .iter()
        .any(|p| matches!(p, PlaceProjection::StorageOffset(_)))
}

impl ResourceBorrowCheckEngine<'_> {
    pub(super) fn check_slot_call(
        &mut self,
        borrows: &BorrowTable,
        writes: &[SlotWrite],
        args: &[Place],
        span: Span,
    ) {
        for write in writes {
            if let Some(arg) = args.get(write.parameter) {
                let target = place_with_suffix(arg, &write.suffix, write.ty);
                self.check_slot_write(borrows, &target, write.operation, span);
            }
        }
    }

    pub(super) fn check_slot_event(
        &mut self,
        borrows: &BorrowTable,
        target: &Place,
        event: CollectionSlotLifecycleEvent,
        span: Span,
    ) {
        use CollectionSlotLifecycleEvent::*;
        let operation = match event {
            BorrowRead { .. } => return,
            MoveOut { .. } => ResourceBorrowOperation::Move,
            InitializeEmpty { .. } | ReplaceInitialized { .. } => ResourceBorrowOperation::Assign,
            DropInitialized { .. } | StorageDealloc { .. } => ResourceBorrowOperation::Drop,
        };
        if let StorageDealloc { .. } = event {
            let mut storage = target.clone();
            if let Some(index) = storage
                .projections
                .iter()
                .position(|p| matches!(p, PlaceProjection::StorageOffset(_)))
            {
                storage.projections.truncate(index);
            }
            self.check_slot_write(borrows, &storage, operation, span);
        } else {
            self.check_slot_write(borrows, target, operation, span);
        }
    }

    pub(super) fn check_slot_write(
        &mut self,
        borrows: &BorrowTable,
        target: &Place,
        operation: ResourceBorrowOperation,
        span: Span,
    ) {
        let resolved = borrows.deref_targets(target);
        let targets = if resolved.is_empty() {
            core::slice::from_ref(target)
        } else {
            &resolved[..]
        };
        for place in targets {
            if let Some(writes) = &mut self.slot_writes {
                if let PlaceRoot::Local(name) = &place.root {
                    if let Some(parameter) = self.parameter_names.iter().position(|p| p == name) {
                        let mut suffix = place.projections.clone();
                        for projection in &mut suffix {
                            if let PlaceProjection::StorageOffset(offset) = projection {
                                if !matches!(offset, ResourceOffset::Known(_)) {
                                    *offset = ResourceOffset::Unknown;
                                }
                            }
                        }
                        let write = SlotWrite {
                            parameter,
                            suffix,
                            ty: place.ty,
                            operation,
                        };
                        if !writes.contains(&write) {
                            writes.push(write);
                        }
                    }
                }
            } else if let Some(binding) = borrows.bindings().iter().find(|binding| {
                is_slot(&binding.source) && overlaps_slot(self.types, &binding.source, place)
            }) {
                let state = borrows.state(&binding.source);
                if matches!(
                    state,
                    BorrowState::Shared { .. } | BorrowState::Unique { .. }
                ) {
                    self.push_conflict(
                        operation,
                        place,
                        state,
                        span,
                        binding.origin.into_iter().collect(),
                    );
                    break;
                }
            }
        }
    }
}

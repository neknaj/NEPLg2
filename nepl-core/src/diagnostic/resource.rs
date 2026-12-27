//! User-facing explanations for the initialization, ownership and borrow checks.
//! Keep the proof state and lowered place names in the checker report.

use alloc::format;
use alloc::string::String;

use super::type_display::type_name;
use super::Diagnostic;
use crate::resource::{
    BorrowState, CellState, CollectionSlotLifecycleOp as SlotOp,
    CollectionSlotLifecycleRefutation as SlotFailure, CollectionSlotState as SlotState, OwnerState,
    Place, PlaceProjection, PlaceRoot, ResourceBorrowDiagnostic, ResourceBorrowOperation as BorrowOp,
    ResourceCheckDiagnostic, ResourceCheckOperation as CellOp, ResourceOwnerDiagnostic,
    ResourceOwnerOperation as OwnerOp,
};
use crate::types::TypeCtx;

fn subject(place: &Place) -> String {
    match &place.root {
        PlaceRoot::Local(name)
            if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') =>
        {
            if place.projections.is_empty() {
                format!("`{name}`")
            } else {
                format!("part of `{name}`")
            }
        }
        PlaceRoot::Return => String::from("the return value"),
        _ => String::from("this value"),
    }
}

pub(crate) fn summary_limit_error(limit: &crate::resource::ResourceSummaryLimit) -> Diagnostic {
    Diagnostic::error_with_code(
        crate::diagnostic_codes::DiagnosticCode::Resource(
            crate::diagnostic_codes::ResourceDiagnosticCode::SummaryLimit,
        ),
        format!("cannot verify the {} `{}`", limit.kind.description(), limit.function),
        limit.span,
    )
    .with_note(format!(
        "The analysis did not converge after {} function checks. The compiler stopped before generating code.",
        limit.recomputations,
    ))
    .with_help("Please report this example with the compiler version and the functions that call each other.")
}

pub(crate) fn cell_error(error: &ResourceCheckDiagnostic, types: &TypeCtx) -> Diagnostic {
    let code = error.diagnostic_code();
    match error {
        ResourceCheckDiagnostic::SummaryLimit(limit) => summary_limit_error(limit),
        ResourceCheckDiagnostic::RawAliasLimit { function, recomputations, span } => {
            Diagnostic::error_with_code(
                code,
                format!("cannot verify the addresses returned by `{function}`"),
                *span,
            )
            .with_help(format!(
                "alias analysis reached its limit after {recomputations} function checks. The compiler could not determine which arguments the return value may refer to. Please report this example as a compiler limitation."
            ))
        }
        ResourceCheckDiagnostic::CellUnavailable {
            operation,
            place,
            state,
            span,
            moved_at,
            ..
        } => {
            let action = cell_action(*operation);
            let value = subject(place);
            let partial = moved_at
                .iter()
                .any(|(source, _)| source.projections.len() > place.projections.len());
            let (why, help) = match state {
                CellState::Uninit => ("it has not been initialized", "initialize the value on every path that reaches this operation"),
                CellState::Initialized(_) => ("it already holds an initialized value", "move out or drop the current value before initializing the same location"),
                CellState::Moved if partial => ("part of it has already been moved", "borrow the field if the earlier use does not need ownership, or replace it before using the whole value"),
                CellState::Moved => ("it has already been moved", "use the value before moving it, or borrow it if the earlier use does not need ownership"),
                CellState::Dropped => ("it has already been dropped", "move this use before the drop or initialize a new value"),
                CellState::MaybeMoved if partial => ("part of it may have been moved on another path", "replace the moved fields on every path before using the whole value"),
                CellState::MaybeMoved => ("it may have been moved on another path", "check which branches transfer ownership and provide a value on every path"),
            };
            let mut diagnostic = Diagnostic::error_with_code(
                code,
                format!("cannot {action} {value} because {why}"),
                *span,
            )
            .with_help(help);
            for (source, origin) in moved_at {
                diagnostic = diagnostic.with_secondary_label(
                    *origin,
                    Some(format!("{} moved here", subject(source))),
                );
            }
            diagnostic
        }
        ResourceCheckDiagnostic::CollectionSlotRefuted { reason, span, .. } => {
            let (message, help) = slot_explanation(*reason, types);
            Diagnostic::error_with_code(code, message, *span).with_help(help)
        }
    }
}

fn cell_action(operation: CellOp) -> &'static str {
    match operation {
        CellOp::Move => "move",
        CellOp::Drop => "drop",
        CellOp::Borrow => "borrow",
        CellOp::Read | CellOp::RawMemoryLoadCell | CellOp::RawMemoryBulkSourceCell => "read",
        CellOp::ReturnValue => "return",
        CellOp::CallArgument => "pass",
        CellOp::IndirectCallee => "call",
        CellOp::MatchScrutinee => "match on",
        CellOp::RawMemoryDeallocAddress | CellOp::RawMemoryDeallocCell => "free",
        CellOp::RawMemoryReallocAddress | CellOp::RawMemoryReallocCell => "reallocate",
        CellOp::RawMemoryStoreCell
        | CellOp::RawMemoryFillCell
        | CellOp::RawMemoryBulkDestinationCell => "write to",
        CellOp::DeclareInitializer
        | CellOp::AssignValue
        | CellOp::ConstructInput
        | CellOp::BranchCondition
        | CellOp::BranchValue
        | CellOp::LoopCondition
        | CellOp::MatchValue
        | CellOp::RawMemoryArgument
        | CellOp::RawMemoryLoadAddress
        | CellOp::RawMemoryStoreAddress
        | CellOp::RawMemoryStoreValue
        | CellOp::RawMemoryFillAddress
        | CellOp::RawMemoryBulkDestinationAddress
        | CellOp::RawMemoryBulkSourceAddress
        | CellOp::RawMemoryBulkCount => "use",
    }
}

fn slot_action(operation: SlotOp) -> &'static str {
    match operation {
        SlotOp::InitializeEmpty => "initialize the element",
        SlotOp::BorrowRead => "borrow the element",
        SlotOp::MoveOut => "move the element out",
        SlotOp::ReplaceInitialized => "replace the element",
        SlotOp::DropInitialized => "drop the element",
        SlotOp::DropTraversal => "drop the elements",
        SlotOp::StorageDealloc => "free the collection's storage",
        SlotOp::StorageRelocate => "relocate the collection's storage",
        SlotOp::ValueTransfer => "transfer the element",
    }
}

fn slot_explanation(reason: SlotFailure, types: &TypeCtx) -> (String, &'static str) {
    match reason {
        SlotFailure::Unavailable { operation, state } => {
            let (why, help) = match state {
                SlotState::Uninitialized => ("the element is uninitialized", "initialize this element before using it"),
                SlotState::Initialized(_) => ("the element is already initialized", "replace the old value or move it out first"),
                SlotState::MaybeInitialized(_) => ("the element is only initialized on some paths", "ensure that the element has the same initialization state on every path"),
                SlotState::Moved(_) => ("the element has been moved out", "store a new value in this position before using it again"),
                SlotState::Dropped(_) => ("the element has already been dropped", "remove the second drop or initialize a new value before this use"),
                SlotState::Released => ("the storage has been freed", "use the element before freeing its storage"),
                SlotState::MaybeReleased => ("the storage may have been freed", "ensure the storage is still owned on every path that reaches this operation"),
            };
            (format!("cannot {} because {why}", slot_action(operation)), help)
        }
        SlotFailure::TypeMismatch { operation, expected, actual } => (
            format!("cannot {} with type `{}` because this operation expects `{}`", slot_action(operation), type_name(types, actual), type_name(types, expected)),
            "check that the element type agrees with the type used to access the collection",
        ),
        SlotFailure::LiveSlotOverwrite { .. } => (
            String::from("initializing this element would overwrite a live value"),
            "move out or drop the old element before storing a new one",
        ),
        SlotFailure::MaybeLiveSlotOverwrite { .. } => (
            String::from("initializing this element may overwrite a live value"),
            "check that every branch leaves this position empty before initializing it",
        ),
        SlotFailure::OwnerTransferRequiresValueProof { operation, .. } => (
            format!("cannot verify the ownership transfer needed to {}", slot_action(operation)),
            "check that the value being transferred comes from the same storage location as the element",
        ),
        SlotFailure::DropRequiresElaboration { operation, .. } => (
            format!("cannot verify the drop needed to {}", slot_action(operation)),
            "check that the drop consumes the value loaded from this element",
        ),
        SlotFailure::StorageRelocateRequiresRawMoveProof => (
            String::from("cannot verify that the elements moved to the new storage"),
            "check that the relocation uses the source and destination of the same memory transfer",
        ),
        SlotFailure::StorageDeallocRequiresRawReleaseProof { .. } => (
            String::from("cannot verify that the collection's storage was freed"),
            "check that the allocator released the same storage that the collection owned",
        ),
        SlotFailure::RangeProofRequired { operation, .. } => (
            format!("cannot verify the initialized range needed to {}", slot_action(operation)),
            "check that each element index is nonnegative and less than the number of initialized elements, even after resizing",
        ),
        SlotFailure::LiveSlotDuringStorageDealloc { .. } => (
            String::from("cannot free the collection's storage while it still owns an element"),
            "move out or drop every initialized element before freeing the storage",
        ),
        SlotFailure::MaybeLiveSlotDuringStorageDealloc { .. } => (
            String::from("the collection may still own an element when its storage is freed"),
            "check that every branch moves out or drops all initialized elements before freeing the storage",
        ),
    }
}

pub(crate) fn owner_error(error: &ResourceOwnerDiagnostic) -> Diagnostic {
    let code = error.diagnostic_code();
    match error {
        ResourceOwnerDiagnostic::SummaryLimit(limit) => summary_limit_error(limit),
        ResourceOwnerDiagnostic::OwnerUnavailable {
            operation,
            place,
            state,
            extent_mismatch,
            span,
            ..
        } => {
            if let Some(mismatch) = extent_mismatch {
                let available = mismatch.available_bytes;
                let required = mismatch.required_bytes;
                let units = |n| if n == 1 { "byte" } else { "bytes" };
                return Diagnostic::error_with_code(
                    code,
                    format!(
                        "this access to {} requires {required} {} from the start of an allocation of {available} {}",
                        subject(place), units(required), units(available)
                    ),
                    *span,
                )
                .with_help("reduce the offset or length, or allocate enough space for the entire range");
            }
            let action = match operation {
                OwnerOp::Dealloc | OwnerOp::DeallocExtent => "free",
                OwnerOp::ReallocInput | OwnerOp::ReallocExtent => "reallocate",
                OwnerOp::Move => "move",
                OwnerOp::Drop => "drop",
                OwnerOp::ReturnValue => "return",
                OwnerOp::CallArgument => "pass",
                OwnerOp::RawMemoryLoadCell | OwnerOp::Read => "read",
                OwnerOp::DeclareInitializer
                | OwnerOp::AssignValue
                | OwnerOp::ExternalIoPayloadExtent
                | OwnerOp::RawMemoryPayloadExtent
                | OwnerOp::RawMemoryStoreValue
                | OwnerOp::BranchValue
                | OwnerOp::MatchValue
                | OwnerOp::ConstructInput => "use",
            };
            let (why, help) = match state {
                OwnerState::NoFreeObligation => ("it does not own the storage", "use the owner returned by the allocator to release the storage"),
                OwnerState::Live { .. } => ("the ownership requirements for this operation are not met", "check that the operation uses the original allocation and a valid extent"),
                OwnerState::Reserved { .. } => ("ownership is pending", "handle the result of the operation that reserved this storage before using it again"),
                OwnerState::Moved => ("ownership has already been transferred", "use the new owner or move this use before the transfer"),
                OwnerState::Freed => ("the storage has already been freed", "free the allocation only once, after its last use"),
                OwnerState::MaybeFreed { .. } => ("the storage may have been freed", "check each branch for an earlier release of the same allocation"),
            };
            Diagnostic::error_with_code(
                code,
                format!("cannot {action} {} because {why}", subject(place)),
                *span,
            )
            .with_help(help)
        }
        ResourceOwnerDiagnostic::OwnerLeaked { place, span, .. }
        | ResourceOwnerDiagnostic::OwnerMaybeLeaked { place, span, .. } => {
            let conditional = matches!(error, ResourceOwnerDiagnostic::OwnerMaybeLeaked { .. })
                || place.projections.iter().any(|projection| {
                    matches!(projection, PlaceProjection::EnumPayload { .. })
                });
            let discarded = matches!(
                &place.root,
                PlaceRoot::Local(name) if crate::hir::discard_span(name).is_some()
            );
            let message = match (discarded, conditional) {
                (true, true) => String::from("`_` discards a value that may own storage"),
                (true, false) => String::from("`_` discards a value that still owns storage"),
                (false, true) => format!("{} may still own storage", subject(place)),
                (false, false) => format!("{} still owns storage", subject(place)),
            };
            let help = if discarded {
                "bind the value to a name, then return it or release its storage"
            } else if conditional {
                "handle every branch that owns storage and return or release the owner before discarding the value"
            } else {
                "return the owner or free its storage before it goes out of scope or is replaced"
            };
            Diagnostic::error_with_code(code, message, *span).with_help(help)
        }
    }
}

pub(crate) fn borrow_error(error: &ResourceBorrowDiagnostic) -> Diagnostic {
    let (operation, place, active, borrowed_at, span) = match error {
        ResourceBorrowDiagnostic::StoredReference { source, target, span, .. } => {
            return Diagnostic::error_with_code(
                error.diagnostic_code(),
                format!(
                    "a reference to {} stored in {} would outlive its owner",
                    subject(source),
                    subject(target)
                ),
                *span,
            )
            .with_help("borrow a value that lives as long as the destination, or replace the reference before leaving this scope");
        }
        ResourceBorrowDiagnostic::MutatesInput { parameter, span, .. } => {
            return Diagnostic::error_with_code(
                error.diagnostic_code(),
                format!("a pure function cannot modify the caller's data through `{parameter}`"),
                *span,
            )
            .with_help("return the updated value, or declare the function with `%impure fn`");
        }
        ResourceBorrowDiagnostic::BorrowConflict {
            operation, place, active, borrowed_at, span, ..
        } => (operation, place, active, borrowed_at, span),
    };
    let with_origins = |mut diagnostic: Diagnostic| {
        for &origin in borrowed_at {
            if !origin.is_empty() && origin != *span {
                diagnostic = diagnostic.with_secondary_label(
                    origin,
                    Some(String::from("this borrow starts here")),
                );
            }
        }
        diagnostic
    };
    let value = match (&place.root, place.projections.as_slice()) {
        (PlaceRoot::Local(name), [PlaceProjection::Deref])
            if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') =>
        {
            format!("`*{name}`")
        }
        _ => subject(place),
    };
    let action = match operation {
        BorrowOp::SharedBorrow => "borrow",
        BorrowOp::UniqueBorrow => "take a mutable reference to",
        BorrowOp::Read => "read",
        BorrowOp::Move => "move",
        BorrowOp::Assign => "assign to",
        BorrowOp::Drop => "drop",
        BorrowOp::ReturnValue => {
            return with_origins(Diagnostic::error_with_code(error.diagnostic_code(),
                format!("returning {value} would let a borrow outlive its owner"), *span))
                .with_help("return an owned value or borrow from storage that remains valid after this function returns");
        }
    };
    let why = match active {
        BorrowState::Shared { .. } => "a shared borrow is still active",
        BorrowState::Unique { .. } => "a mutable borrow is still active",
        BorrowState::Released | BorrowState::Unborrowed => "the required borrow is not active",
    };
    with_origins(Diagnostic::error_with_code(
        error.diagnostic_code(),
        format!("cannot {action} {value} because {why}"),
        *span,
    ))
    .with_help("move this operation after the last use of the conflicting borrow")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::ResourceId;
    use crate::span::{FileId, Span};

    #[test]
    fn alias_limit_identifies_the_affected_function_without_asserting_a_program_error() {
        let span = Span::new(FileId(3), 7, 20);
        let d = cell_error(
            &ResourceCheckDiagnostic::RawAliasLimit {
                function: "select_buffer".into(),
                recomputations: 12,
                span,
            },
            &TypeCtx::new(),
        );
        assert_eq!(d.code.as_str(), "resource.raw.alias_limit");
        assert_eq!(d.primary.span, span);
        assert!(d.message.contains("select_buffer"));
        assert!(d.helps.iter().any(|help| help.contains("12 function checks")));
    }

    #[test]
    fn range_proof_reports_missing_evidence_without_claiming_an_out_of_bounds_access() {
        let ctx = TypeCtx::new();
        let span = Span::new(FileId(1), 12, 16);
        let problem = ResourceCheckDiagnostic::CollectionSlotRefuted {
            function: "free__Vec_T_DropPayload__unit__imp".into(),
            target: Place::temporary(ResourceId(42), ctx.i32()),
            reason: SlotFailure::RangeProofRequired {
                operation: SlotOp::DropTraversal,
                slot_ty: Some(ctx.i32()),
            },
            span,
        };
        let d = cell_error(&problem, &ctx);
        assert_eq!(d.primary.span, span);
        assert_eq!(d.code, problem.diagnostic_code());
        assert!(d.message.contains("cannot verify") && d.message.contains("drop the elements"));
        assert!(d.helps[0].contains("nonnegative") && d.helps[0].contains("less than"));
        for repr in [
            "ResourceId",
            "Place",
            "TypeId",
            "free__",
            "RangeProofRequired",
        ] {
            assert!(!d.message.contains(repr));
        }
    }

    #[test]
    fn distinguishes_a_live_element_from_a_possibly_live_element() {
        let types = TypeCtx::new();
        let slot_ty = types.i32();
        let (live, _) = slot_explanation(
            SlotFailure::LiveSlotDuringStorageDealloc { slot_ty },
            &types,
        );
        let (maybe, _) = slot_explanation(
            SlotFailure::MaybeLiveSlotDuringStorageDealloc {
                slot_ty: Some(slot_ty),
            },
            &types,
        );
        assert!(live.contains("still owns an element"));
        assert!(maybe.contains("may still own"));
        let (wrong_type, _) = slot_explanation(
            SlotFailure::TypeMismatch {
                operation: SlotOp::BorrowRead,
                expected: types.bool(),
                actual: types.i32(),
            },
            &types,
        );
        assert!(wrong_type.contains("type `i32`") && wrong_type.contains("expects `bool`"));
    }

    #[test]
    fn identifies_the_local_and_the_conflicting_borrow() {
        let d = borrow_error(&ResourceBorrowDiagnostic::BorrowConflict {
            function: "move_item".into(),
            operation: BorrowOp::Move,
            place: Place::local("items".into(), TypeCtx::new().i32()),
            active: BorrowState::Shared { count: 1 },
            borrowed_at: alloc::vec![Span::new(FileId(1), 3, 9), Span::dummy()],
            span: Span::dummy(),
        });
        assert_eq!(
            d.message,
            "cannot move `items` because a shared borrow is still active"
        );
        assert_eq!(d.secondary.len(), 1);
        assert_eq!(d.secondary[0].span, Span::new(FileId(1), 3, 9));
    }
}

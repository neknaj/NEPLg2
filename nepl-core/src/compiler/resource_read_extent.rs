//! 未初期化の読み出しと同じ確保領域に対する範囲検査の診断を照合する。
//! 診断の優先順位は検査の合否や要約に影響しない。

use crate::resource::{
    CellState, OwnerState, Place, PlaceRoot, ResourceCheckDiagnostic, ResourceCheckOperation,
    ResourceOwnerDiagnostic, ResourceOwnerOperation,
};
use crate::span::Span;

fn uninitialized_read(cell: &ResourceCheckDiagnostic) -> Option<(&str, Span, &Place)> {
    match cell {
        ResourceCheckDiagnostic::CellUnavailable {
            function,
            operation: ResourceCheckOperation::RawMemoryLoadCell,
            state: CellState::Uninit,
            span,
            place,
            ..
        } if place.root != PlaceRoot::Unknown => Some((function, *span, place)),
        _ => None,
    }
}

pub(super) fn is_uninitialized_read(cell: &ResourceCheckDiagnostic) -> bool {
    uninitialized_read(cell).is_some()
}

/// 同一の式が複数の領域にアクセスする場合があるため、確保元の射影まで照合する。
pub(super) fn same_read_extent(
    cell: &ResourceCheckDiagnostic,
    owner: &ResourceOwnerDiagnostic,
) -> bool {
    let Some((callee, read_span, address)) = uninitialized_read(cell) else {
        return false;
    };
    let ResourceOwnerDiagnostic::OwnerUnavailable {
        function,
        operation: ResourceOwnerOperation::RawMemoryPayloadExtent
            | ResourceOwnerOperation::ExternalIoPayloadExtent,
        state: OwnerState::Live { .. },
        place,
        span,
        extent_mismatch: Some(extent),
    } = owner else {
        return false;
    };
    callee == function.as_str()
        && read_span == *span
        && extent.required_bytes > extent.available_bytes
        && address.root == place.root
        && address.projections.starts_with(&place.projections)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::{OwnerExtentMismatch, OwnerStorageExtent, PlaceProjection, StorageId};
    use crate::span::FileId;
    use alloc::string::String;
    use alloc::vec::Vec;

    #[test]
    fn a_known_extent_only_explains_an_uninitialized_read_from_the_same_projection() {
        let types = crate::types::TypeCtx::new();
        let span = Span::new(FileId(4), 60, 90);
        let mut field = Place::local(String::from("data"), types.i32());
        field.projections.push(PlaceProjection::Field { index: 1, offset_bytes: 4 });
        let mut address = field.clone();
        address.projections.push(PlaceProjection::Deref);
        let read = |name: &str, cell_span, place, state| ResourceCheckDiagnostic::CellUnavailable {
            function: String::from(name),
            operation: ResourceCheckOperation::RawMemoryLoadCell,
            place,
            state,
            span: cell_span,
            moved_at: Vec::new(),
        };
        let extent = ResourceOwnerDiagnostic::OwnerUnavailable {
            function: String::from("scan"),
            operation: ResourceOwnerOperation::RawMemoryPayloadExtent,
            state: OwnerState::Live {
                storage: StorageId(0),
                extent: OwnerStorageExtent::Unknown,
            },
            place: field,
            span,
            extent_mismatch: Some(OwnerExtentMismatch { required_bytes: 5, available_bytes: 4 }),
        };
        let valid = |name: &str, span, place, state| {
            same_read_extent(&read(name, span, place, state), &extent)
        };
        assert!(valid("scan", span, address.clone(), CellState::Uninit));
        assert!(!valid("copy", span, address.clone(), CellState::Uninit));
        assert!(!valid("scan", Span::new(FileId(5), 60, 90), address.clone(), CellState::Uninit));
        assert!(!valid("scan", span, address.clone(), CellState::Moved));
        address.projections[0] = PlaceProjection::Field { index: 0, offset_bytes: 0 };
        assert!(!valid("scan", span, address, CellState::Uninit));
    }
}

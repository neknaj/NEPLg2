extern crate alloc;

use crate::span::Span;

use super::cell_state::CellTable;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{BorrowKind, CellState, Place};
use super::place_utils::should_track;
use super::report::ResourceCheckOperation;

impl ResourceCheckEngine<'_> {
    pub(super) fn ensure_no_live_non_copy_raw_cells(
        &mut self,
        cells: &CellTable,
        raw_aliases: &RawCellAddressAliases,
        address: &Place,
        operation: ResourceCheckOperation,
        span: Span,
    ) -> bool {
        self.ensure_no_live_non_copy_raw_cells_at(
            cells,
            raw_aliases,
            address,
            None,
            operation,
            span,
        )
    }

    pub(super) fn ensure_no_live_non_copy_raw_cells_at(
        &mut self,
        cells: &CellTable,
        raw_aliases: &RawCellAddressAliases,
        address: &Place,
        access_ty: Option<crate::types::TypeId>,
        operation: ResourceCheckOperation,
        span: Span,
    ) -> bool {
        let mut conflicts = cells.live_non_copy_raw_cells_at(address, access_ty, self.types);
        for candidate in raw_aliases.conditional_aliases_for(address) {
            for entry in cells.live_non_copy_raw_cells_at(&candidate, access_ty, self.types) {
                if !conflicts.contains(&entry) {
                    conflicts.push(entry);
                }
            }
        }
        for conflict in &conflicts {
            self.push_unavailable(operation, &conflict.place, conflict.state.clone(), span);
        }
        conflicts.is_empty()
    }

    pub(super) fn ensure_args(
        &mut self,
        cells: &mut CellTable,
        args: &[Place],
        operation: ResourceCheckOperation,
        span: Span,
    ) -> bool {
        let mut available = true;
        for arg in args {
            available &= self.ensure_available(cells, arg, operation, span);
        }
        available
    }

    pub(super) fn consume_args(
        &mut self,
        cells: &mut CellTable,
        args: &[Place],
        operation: ResourceCheckOperation,
        span: Span,
    ) -> bool {
        let mut available = true;
        for arg in args {
            available &= self.consume_by_value(cells, arg, operation, span);
        }
        available
    }

    pub(super) fn consume_by_value(
        &mut self,
        cells: &mut CellTable,
        place: &Place,
        operation: ResourceCheckOperation,
        span: Span,
    ) -> bool {
        if !self.ensure_available(cells, place, operation, span) {
            return false;
        }
        if should_track(place) && !self.types.is_copy(place.ty) {
            cells.set_state(place, CellState::Moved);
        }
        true
    }

    pub(super) fn ensure_available(
        &mut self,
        cells: &CellTable,
        place: &Place,
        operation: ResourceCheckOperation,
        span: Span,
    ) -> bool {
        self.ensure_available_with_aliases(cells, place, None, operation, span)
    }

    pub(super) fn ensure_available_with_aliases(
        &mut self,
        cells: &CellTable,
        place: &Place,
        aliases: Option<&RawCellAddressAliases>,
        operation: ResourceCheckOperation,
        span: Span,
    ) -> bool {
        if !should_track(place) {
            return true;
        }
        let state = cells.availability_state_with_aliases(self.types, place, aliases);
        let state = if operation == ResourceCheckOperation::RawMemoryLoadCell {
            cells.read_failure_state(place, state)
        } else {
            state
        };
        self.check_available_state(place, state, operation, span)
    }

    pub(super) fn ensure_borrow_source_available(
        &mut self,
        cells: &CellTable,
        place: &Place,
        kind: BorrowKind,
        span: Span,
    ) -> bool {
        if !should_track(place) {
            return true;
        }
        let state = cells.availability_state_for_borrow(self.types, place, kind);
        self.check_available_state(place, state, ResourceCheckOperation::Borrow, span)
    }

    fn check_available_state(
        &mut self,
        place: &Place,
        state: CellState,
        operation: ResourceCheckOperation,
        span: Span,
    ) -> bool {
        match state {
            CellState::Initialized(_) => true,
            state => {
                self.push_unavailable(operation, place, state, span);
                false
            }
        }
    }
}

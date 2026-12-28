use crate::span::Span;

use super::cell_state::CellTable;
use super::external_io_iov_layout::{
    iov_buffer_pointer_cells, iov_length_cell, raw_cell_is_under_any_address,
};
use super::host_memory_address::host_memory_address_place;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{CellState, Place};
use super::place_utils::raw_memory_unknown_offset_cell_place;
use super::report::ResourceCheckOperation;

impl ResourceCheckEngine<'_> {
    pub(super) fn ensure_iov_descriptor_cells_available(
        &mut self,
        cells: &CellTable,
        raw_aliases: &RawCellAddressAliases,
        iovs: Option<&Place>,
        iov_count: Option<&Place>,
        span: Span,
    ) -> bool {
        let (Some(iovs), Some(iov_count)) = (iovs, iov_count) else {
            return true;
        };
        let iovs = host_memory_address_place(self.types, raw_aliases, iovs);
        let mut available = true;
        for buffer_cell in iov_buffer_pointer_cells(raw_aliases, &iovs, iov_count, self.types.i32()) {
            available &= self.ensure_raw_cell_available_through_aliases(
                cells,
                raw_aliases,
                &buffer_cell,
                ResourceCheckOperation::RawMemoryLoadCell,
                span,
            );
            if let Some(length_cell) = iov_length_cell(&buffer_cell, self.types.i32()) {
                available &= self.ensure_raw_cell_available_through_aliases(
                    cells,
                    raw_aliases,
                    &length_cell,
                    ResourceCheckOperation::RawMemoryLoadCell,
                    span,
                );
            }
        }
        available
    }

    pub(super) fn ensure_iov_write_buffers_available(
        &mut self,
        cells: &CellTable,
        raw_aliases: &RawCellAddressAliases,
        iovs: Option<&Place>,
        iov_count: Option<&Place>,
        span: Span,
    ) -> bool {
        let (Some(iovs), Some(iov_count)) = (iovs, iov_count) else {
            return true;
        };
        let iovs = host_memory_address_place(self.types, raw_aliases, iovs);
        let iov_aliases = raw_aliases.aliases_for(&iovs);
        let mut available = true;
        for buffer_cell in iov_buffer_pointer_cells(raw_aliases, &iovs, iov_count, self.types.i32()) {
            let length_cell = iov_length_cell(&buffer_cell, self.types.i32())
                .map(|cell| raw_aliases.canonicalize(&cell));
            for buffer in raw_aliases.aliases_for(&buffer_cell) {
                if buffer == buffer_cell || raw_cell_is_under_any_address(&buffer, &iov_aliases) {
                    continue;
                }
                available &= self.ensure_raw_payload_buffer_available(
                    cells,
                    raw_aliases,
                    &buffer,
                    length_cell.as_ref(),
                    span,
                );
            }
        }
        available
    }

    pub(super) fn ensure_raw_payload_buffer_available(
        &mut self,
        cells: &CellTable,
        raw_aliases: &RawCellAddressAliases,
        buffer: &Place,
        length: Option<&Place>,
        span: Span,
    ) -> bool {
        let buffer = host_memory_address_place(self.types, raw_aliases, buffer);
        let candidates = raw_aliases.aliases_for(&buffer);
        if candidates
            .iter()
            .any(|candidate| cells.raw_cell_is_untracked_external(candidate))
        {
            return true;
        }
        if candidates.iter().any(|candidate| {
            let cell = raw_memory_unknown_offset_cell_place(candidate, self.types.i32());
            matches!(
                cells.availability_state_with_types(self.types, &cell),
                CellState::Initialized(_)
            )
        }) {
            return true;
        }
        if let Some(length) = length {
            if candidates.iter().any(|candidate| {
                cells.raw_range_initialized_for_count(
                    candidate,
                    length,
                    self.types.i32(),
                    raw_aliases,
                )
            }) {
                return true;
            }
        }
        let cell = raw_memory_unknown_offset_cell_place(&buffer, self.types.i32());
        self.ensure_available(
            cells,
            &cell,
            ResourceCheckOperation::RawMemoryLoadCell,
            span,
        )
    }

    fn ensure_raw_cell_available_through_aliases(
        &mut self,
        cells: &CellTable,
        raw_aliases: &RawCellAddressAliases,
        cell: &Place,
        operation: ResourceCheckOperation,
        span: Span,
    ) -> bool {
        // I/O descriptors are often built through local aliases of raw allocation results.
        // The descriptor cell and its canonical raw-address alias denote the same ABI
        // memory slot, so availability through any raw-address alias is enough.
        if raw_aliases.aliases_for(cell).iter().any(|alias| {
            matches!(
                cells.availability_state_with_types(self.types, alias),
                CellState::Initialized(_)
            )
        }) {
            return true;
        }
        self.ensure_available(cells, cell, operation, span)
    }
}

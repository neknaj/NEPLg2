use crate::span::Span;

use super::external_io_iov_layout::{iov_array_len, IOVEC_BYTES};
use super::host_memory_contract::{HostMemoryDirection, HostMemorySpan};
use super::initialized_alias::RawCellAddressAliases;
use super::model::Place;
use super::owner_check::ResourceOwnerCheckEngine;
use super::owner_raw_view::RawAddressViewTable;
use super::owner_state::OwnerTable;
use super::report::ResourceOwnerOperation;

impl ResourceOwnerCheckEngine<'_> {
    pub(super) fn ensure_iov_descriptor_owner_extent_available(
        &mut self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        raw_views: &RawAddressViewTable,
        args: &[Place],
        iovs_arg: usize,
        iov_count_arg: usize,
        contract: &HostMemorySpan,
        operation: ResourceOwnerOperation,
        span: Span,
    ) -> bool {
        let Some(iovs) = args.get(iovs_arg) else {
            return true;
        };
        let required = args
            .get(iov_count_arg)
            .and_then(|n| iov_array_len(raw_aliases, n))
            .map(|count| u64::from(count) * u64::from(IOVEC_BYTES));
        if required == Some(0) {
            return true;
        }
        let Some(bytes) = required.and_then(|n| i32::try_from(n).ok()) else {
            if let Some(bytes) = required {
                if !self.check_wide_host_extent(owners, raw_aliases, iovs, bytes, operation, span) {
                    return false;
                }
            }
            self.try_record_deferred_memory_span_requirement(raw_aliases, contract, args, operation);
            return true;
        };
        let length = Place::i32_constant(bytes, self.types.i32());
        self.ensure_memory_payload_extent_available(
            owners,
            raw_aliases,
            raw_views,
            iovs,
            &length,
            HostMemoryDirection::Input,
            operation,
            span,
        )
    }
}

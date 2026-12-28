use crate::span::Span;

use super::host_memory_address::host_memory_address_place;
use super::host_memory_contract::{HostMemoryLength, HostMemorySpan};
use super::initialized_alias::RawCellAddressAliases;
use super::model::Place;
use super::owner_check::ResourceOwnerCheckEngine;
use super::owner_host_payload_extent::find_host_payload_owner;
use super::owner_raw_view::RawAddressViewTable;
use super::owner_state::OwnerTable;
use super::report::ResourceOwnerOperation;

impl ResourceOwnerCheckEngine<'_> {
    pub(super) fn ensure_direct_memory_contract_owner_span_available(
        &mut self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        raw_views: &RawAddressViewTable,
        contract: &HostMemorySpan,
        args: &[Place],
        operation: ResourceOwnerOperation,
        span: Span,
    ) -> bool {
        let HostMemorySpan::Direct {
            address_arg,
            length,
            direction,
            ..
        } = *contract
        else {
            return true;
        };

        let Some(address) = args.get(address_arg) else {
            return true;
        };
        let Some(length) = length.resolve(args, self.types.i32(), raw_aliases) else {
            if let HostMemoryLength::ArgScaled {
                arg,
                bytes_per_item,
            } = length
            {
                let required = args
                    .get(arg)
                    .and_then(|count| raw_aliases.i32_value(count))
                    .and_then(|count| u64::try_from(count).ok())
                    .and_then(|count| count.checked_mul(u64::try_from(bytes_per_item).ok()?));
                if let Some(bytes) = required {
                    if !self.check_wide_host_extent(
                        owners, raw_aliases, address, bytes, operation, span,
                    ) {
                        return false;
                    }
                }
            }
            if self.try_record_deferred_memory_span_requirement(
                raw_aliases,
                contract,
                args,
                operation,
            ) {
                return true;
            }
            return true;
        };
        self.ensure_memory_payload_extent_available(
            owners,
            raw_aliases,
            raw_views,
            address,
            &length,
            direction,
            operation,
            span,
        )
    }

    /// 必要量が i32 に収まらなくても、確保量と比較するまでは積を u64 で保持する。
    pub(super) fn check_wide_host_extent(
        &mut self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        address: &Place,
        bytes: u64,
        operation: ResourceOwnerOperation,
        span: Span,
    ) -> bool {
        let buffer = host_memory_address_place(self.types, raw_aliases, address);
        if let Some(owner) = find_host_payload_owner(owners, raw_aliases, &buffer) {
            if let Some(mismatch) = owner.known_extent_mismatch(raw_aliases, bytes) {
                self.push_unavailable_with_extent(
                    operation,
                    &owner.owner,
                    owner.state,
                    Some(mismatch),
                    span,
                );
                return false;
            }
        }
        true
    }
}

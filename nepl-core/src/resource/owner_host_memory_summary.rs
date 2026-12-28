extern crate alloc;

use alloc::vec::Vec;

#[cfg(test)]
mod tests;

use crate::span::Span;
use crate::types::TypeCtx;

use super::host_memory_contract::{
    HostMemoryDirectUnit, HostMemoryDirection, HostMemoryInitializedLength, HostMemoryLength,
    HostMemorySpan,
};
use super::initialized_alias::RawCellAddressAliases;
use super::model::{
    I32ValueCondition, Place, PlaceProjection, PlaceRoot, ResourceI32RelationOp, ResourceLocal,
    ResourceOffset,
};
use super::owner_check::ResourceOwnerCheckEngine;
use super::owner_raw_view::RawAddressViewTable;
use super::owner_state::OwnerTable;
use super::place_utils::push_unique_place;
use super::report::ResourceOwnerOperation;
use super::summary::{OwnerMemoryArgSummary, OwnerMemorySpanRequirement, OwnerReturnSummary};
use super::summary_recursion::widen_recursive_access;
use super::summary_projection::{
    instantiate_summary_place_with_types_and_aliases,
    summary_place_for_params_with_scalar_aliases_and_types, SummaryPlace,
};

impl ResourceOwnerCheckEngine<'_> {
    pub(super) fn try_record_deferred_memory_span_requirement(
        &mut self,
        raw_aliases: &RawCellAddressAliases,
        contract: &HostMemorySpan,
        args: &[Place],
        operation: ResourceOwnerOperation,
    ) -> bool {
        let Some(requirement) = summarize_memory_span_requirement(
            self.types,
            raw_aliases,
            self.params,
            contract,
            args,
            operation,
        ) else {
            return false;
        };
        if !self
            .memory_span_requirements
            .iter()
            .any(|existing| existing == &requirement)
        {
            self.memory_span_requirements.push(requirement);
        }
        true
    }

    pub(super) fn try_record_deferred_direct_memory_span_requirement(
        &mut self,
        raw_aliases: &RawCellAddressAliases,
        address: &Place,
        length: &Place,
        direction: HostMemoryDirection,
        operation: ResourceOwnerOperation,
    ) -> bool {
        let contract = HostMemorySpan::Direct {
            address_arg: 0,
            length: HostMemoryLength::Arg(1),
            initialized_length: HostMemoryInitializedLength::SameAsLength,
            unit: HostMemoryDirectUnit::Bytes,
            direction,
        };
        if let Some((base_address, base_length)) =
            direct_symbolic_slice_base_requirement(raw_aliases, address, length)
        {
            return self.try_record_deferred_memory_span_requirement(
                raw_aliases,
                &contract,
                &[base_address, base_length],
                operation,
            );
        }
        self.try_record_deferred_memory_span_requirement(
            raw_aliases,
            &contract,
            &[address.clone(), length.clone()],
            operation,
        )
    }

    pub(super) fn apply_owner_memory_span_requirements(
        &mut self,
        owners: &OwnerTable,
        raw_aliases: &mut RawCellAddressAliases,
        raw_views: &RawAddressViewTable,
        args: &[Place],
        summary: &OwnerReturnSummary,
        span: Span,
    ) -> bool {
        let mut available = true;
        let recursive = self.summaries.is_recursive_target(&summary.function);
        for requirement in &summary.memory_span_requirements {
            let first = self.memory_span_requirements.len();
            let instantiated_args =
                instantiate_memory_requirement_args(self.types, raw_aliases, args, requirement);
            available &= self.ensure_memory_contract_owner_span_available(
                owners,
                raw_aliases,
                raw_views,
                &requirement.span,
                &instantiated_args,
                requirement.operation,
                span,
            );
            if recursive {
                widen_deferred_requirements(&mut self.memory_span_requirements, first, requirement);
            }
        }
        available
    }
}

/// 再帰する辺で繰り返し加算される変位を未知の位置に集約する。
/// 検証済みの範囲は追加されない。引数の順序だけが変わる場合は変位を保持する。
fn widen_deferred_requirements(
    requirements: &mut Vec<OwnerMemorySpanRequirement>,
    first: usize,
    source: &OwnerMemorySpanRequirement,
) {
    let mut index = first;
    while index < requirements.len() {
        let (prior, pending) = requirements.split_at_mut(index);
        let next = &mut pending[0];
        for (arg, original) in next.args.iter_mut().zip(&source.args) {
            if let (OwnerMemoryArgSummary::Parameter(out), OwnerMemoryArgSummary::Parameter(input)) =
                (arg, original)
            {
                widen_recursive_access(&input.suffix, &mut out.suffix);
            }
        }
        if prior.contains(next) {
            requirements.remove(index);
        } else {
            index += 1;
        }
    }
}

fn summarize_memory_span_requirement(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    params: &[ResourceLocal],
    contract: &HostMemorySpan,
    args: &[Place],
    operation: ResourceOwnerOperation,
) -> Option<OwnerMemorySpanRequirement> {
    let referenced = referenced_host_memory_args(contract);
    let mut summarized_args = args
        .iter()
        .map(|arg| OwnerMemoryArgSummary::Unknown { ty: arg.ty })
        .collect::<Vec<_>>();
    for (index, role) in referenced {
        let arg = args.get(index)?;
        summarized_args[index] = summarize_memory_arg(types, raw_aliases, params, arg, role)?;
    }
    Some(OwnerMemorySpanRequirement {
        span: *contract,
        args: summarized_args,
        operation,
    })
}

#[derive(Clone, Copy)]
enum HostMemoryArgRole {
    Address,
    Scalar,
}

fn referenced_host_memory_args(contract: &HostMemorySpan) -> Vec<(usize, HostMemoryArgRole)> {
    let mut out = Vec::new();
    match *contract {
        HostMemorySpan::Direct {
            address_arg,
            length,
            ..
        } => {
            push_unique_arg(&mut out, address_arg, HostMemoryArgRole::Address);
            push_host_memory_length_arg(&mut out, length);
        }
        HostMemorySpan::IovDescriptor {
            iovs_arg,
            iov_count_arg,
        }
        | HostMemorySpan::IovPayload {
            iovs_arg,
            iov_count_arg,
            ..
        } => {
            push_unique_arg(&mut out, iovs_arg, HostMemoryArgRole::Address);
            push_unique_arg(&mut out, iov_count_arg, HostMemoryArgRole::Scalar);
        }
    }
    out
}

fn push_host_memory_length_arg(
    out: &mut Vec<(usize, HostMemoryArgRole)>,
    length: HostMemoryLength,
) {
    match length {
        HostMemoryLength::Arg(arg) | HostMemoryLength::ArgScaled { arg, .. } => {
            push_unique_arg(out, arg, HostMemoryArgRole::Scalar);
        }
        HostMemoryLength::ConstI32(_) => {}
    }
}

fn summarize_memory_arg(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    params: &[ResourceLocal],
    arg: &Place,
    role: HostMemoryArgRole,
) -> Option<OwnerMemoryArgSummary> {
    if let Some(value) = i32_constant_value(raw_aliases, arg) {
        return Some(OwnerMemoryArgSummary::I32Constant { value, ty: arg.ty });
    }
    match role {
        HostMemoryArgRole::Address => {
            parameter_address_source_for_host_memory_arg(types, raw_aliases, params, arg)
        }
        HostMemoryArgRole::Scalar => {
            parameter_scalar_source_for_host_memory_arg(types, raw_aliases, params, arg)
        }
    }
    .map(OwnerMemoryArgSummary::Parameter)
}

fn direct_symbolic_slice_base_requirement(
    raw_aliases: &RawCellAddressAliases,
    address: &Place,
    length: &Place,
) -> Option<(Place, Place)> {
    let (base_address, offset) = address_without_symbolic_offset(address)?;
    if raw_aliases.i32_condition_truth(&offset, I32ValueCondition::NonNegative) != Some(true) {
        return None;
    }
    if raw_aliases.i32_value(length) == Some(1) {
        for base_length in raw_aliases.i32_strict_upper_bound_candidates(&offset) {
            return Some((base_address, base_length));
        }
    }
    for (base_length, subtrahend) in raw_aliases.i32_difference_sources(length) {
        if raw_aliases.canonicalize_scalar(&subtrahend) != raw_aliases.canonicalize_scalar(&offset)
        {
            continue;
        }
        if raw_aliases.i32_relation_truth(&offset, ResourceI32RelationOp::Lt, &base_length)
            != Some(true)
        {
            continue;
        }
        return Some((base_address, base_length));
    }
    None
}

fn address_without_symbolic_offset(address: &Place) -> Option<(Place, Place)> {
    let offset_index = address.projections.iter().position(|projection| {
        matches!(
            projection,
            PlaceProjection::StorageOffset(ResourceOffset::Symbolic { .. })
        )
    })?;
    let PlaceProjection::StorageOffset(ResourceOffset::Symbolic { place: offset }) =
        &address.projections[offset_index]
    else {
        return None;
    };
    let mut base = address.clone();
    base.projections.remove(offset_index);
    Some((base, *offset.clone()))
}

fn i32_constant_value(raw_aliases: &RawCellAddressAliases, arg: &Place) -> Option<i32> {
    match arg.root {
        PlaceRoot::I32Constant(value) => Some(value),
        _ => raw_aliases.i32_value(arg),
    }
}

fn parameter_address_source_for_host_memory_arg(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    params: &[ResourceLocal],
    arg: &Place,
) -> Option<SummaryPlace> {
    let mut candidates = Vec::new();
    push_unique_place(&mut candidates, arg);
    push_unique_place(&mut candidates, &raw_aliases.canonicalize(arg));
    for alias in raw_aliases.aliases_for(arg) {
        push_unique_place(&mut candidates, &alias);
    }
    for alias in raw_aliases.prefix_aliases_for(arg) {
        push_unique_place(&mut candidates, &alias);
    }
    for alias in raw_aliases.scalar_aliases_for_value(arg) {
        push_unique_place(&mut candidates, &alias);
    }
    parameter_source_for_candidates(types, raw_aliases, params, candidates)
}

fn parameter_scalar_source_for_host_memory_arg(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    params: &[ResourceLocal],
    arg: &Place,
) -> Option<SummaryPlace> {
    let mut candidates = Vec::new();
    push_scalar_candidate(&mut candidates, arg);
    push_scalar_candidate(&mut candidates, &raw_aliases.canonicalize_scalar(arg));
    for alias in raw_aliases.scalar_aliases_for_value(arg) {
        push_scalar_candidate(&mut candidates, &alias);
    }
    for alias in raw_aliases.aliases_for(arg) {
        push_scalar_candidate(&mut candidates, &alias);
    }
    parameter_source_for_candidates(types, raw_aliases, params, candidates)
}

fn push_scalar_candidate(candidates: &mut Vec<Place>, place: &Place) {
    if !place_has_raw_address_projection(place) {
        push_unique_place(candidates, place);
    }
}

/// アドレスの基底とオフセットの両方を仮引数に対応付ける。
/// 関数内にだけ存在する一時値の番号は呼び出し元では別の値を指す。
fn parameter_source_for_candidates(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    params: &[ResourceLocal],
    candidates: Vec<Place>,
) -> Option<SummaryPlace> {
    candidates.into_iter().find_map(|candidate| {
        summary_place_for_params_with_scalar_aliases_and_types(
            params,
            types,
            raw_aliases,
            &candidate,
        )
    })
}

fn place_has_raw_address_projection(place: &Place) -> bool {
    place.projections.iter().any(|projection| {
        matches!(
            projection,
            PlaceProjection::Deref | PlaceProjection::StorageOffset(_)
        )
    })
}

fn instantiate_memory_requirement_args(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    args: &[Place],
    requirement: &OwnerMemorySpanRequirement,
) -> Vec<Place> {
    requirement
        .args
        .iter()
        .map(|arg| instantiate_memory_requirement_arg(types, raw_aliases, args, arg))
        .collect()
}

fn instantiate_memory_requirement_arg(
    types: &TypeCtx,
    raw_aliases: &RawCellAddressAliases,
    args: &[Place],
    arg: &OwnerMemoryArgSummary,
) -> Place {
    match arg {
        OwnerMemoryArgSummary::Unknown { ty } => Place::unknown(*ty),
        OwnerMemoryArgSummary::Parameter(source) => {
            instantiate_summary_place_with_types_and_aliases(types, args, Some(raw_aliases), source)
                .unwrap_or_else(|| Place::unknown(source.ty))
        }
        OwnerMemoryArgSummary::I32Constant { value, ty } => Place::i32_constant(*value, *ty),
    }
}

fn push_unique_arg(
    out: &mut Vec<(usize, HostMemoryArgRole)>,
    value: usize,
    role: HostMemoryArgRole,
) {
    if !out.iter().any(|(existing, _)| *existing == value) {
        out.push((value, role));
    }
}

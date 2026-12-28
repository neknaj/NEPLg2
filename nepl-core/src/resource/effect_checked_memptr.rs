use alloc::string::String;
use alloc::vec::Vec;

use crate::span::Span;
use crate::types::TypeCtx;

use super::compiler_memory_place::mem_ptr_raw_field_place;
use super::effect_check::ResourceEffectBoundaryEngine;
use super::effect_diagnostic::ResourceEffectBoundaryDiagnostic;
use super::effect_identity::{RawIdentityOrigin, RawIdentityTable};
use super::effect_pointer_alias::RawPointerAliasTable;
use super::effect_region_input::region_input_raw;
use super::model::{EffectOp, Place, PlaceRoot};
use super::place_utils::checked_mem_ptr_wrapper_arg_indices;
use super::raw_pointer_type::type_can_carry_checked_pointer_input;

/// 所有トークンのアドレスだけを、呼び出し元が所有する領域の由来として記録する。
/// 引数の集成型に含まれる別のポインタや、長さを表す整数にはこの証明を与えない。
pub(super) fn seed_checked_pointer_input(
    types: &TypeCtx,
    identities: &mut RawIdentityTable,
    parameter: &Place,
    index: usize,
    span: Span,
    proven: bool,
) {
    if proven {
        if let Some(raw) = region_input_raw(types, parameter) {
            identities.mark_many(&raw, &[RawIdentityOrigin::region_parameter(index, span)]);
            return;
        }
    }
    if type_can_carry_checked_pointer_input(types, parameter.ty) {
        identities.mark_unproven(parameter);
    }
}

impl ResourceEffectBoundaryEngine<'_> {
    pub(super) fn report_unproven_checked_mem_ptr_access(
        &mut self,
        identities: &RawIdentityTable,
        pointer_aliases: &RawPointerAliasTable,
        effect: &EffectOp,
        args: &[Place],
        span: Span,
    ) {
        let Some(types) = self.types else {
            return;
        };
        let EffectOp::UnsafeMemory { operation } = effect else {
            return;
        };
        for index in checked_mem_ptr_wrapper_arg_indices(types, *operation, args) {
            let Some(ptr) = args.get(index) else {
                continue;
            };
            let raw = mem_ptr_raw_field_place(types, ptr, types.i32());
            match checked_mem_ptr_access_proof(identities, pointer_aliases, &raw) {
                CheckedMemPtrAccessProof::RegionIdentity
                | CheckedMemPtrAccessProof::NullSentinel => {}
                CheckedMemPtrAccessProof::Unproven => {
                    self.diagnostics.push(
                        ResourceEffectBoundaryDiagnostic::CheckedMemPtrOutsideBoundary {
                            function: String::from(self.function),
                            operation: *operation,
                            argument_index: index,
                            place: raw,
                            span,
                        },
                    );
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CheckedMemPtrAccessProof {
    RegionIdentity,
    NullSentinel,
    Unproven,
}

pub(super) fn record_pointer_origin(
    identities: &mut RawIdentityTable,
    pointer_aliases: &RawPointerAliasTable,
    raw: &Place,
) {
    if checked_mem_ptr_access_proof(identities, pointer_aliases, raw)
        == CheckedMemPtrAccessProof::Unproven
    {
        identities.mark_unproven(raw);
    }
}

fn checked_mem_ptr_access_proof(
    identities: &RawIdentityTable,
    pointer_aliases: &RawPointerAliasTable,
    raw: &Place,
) -> CheckedMemPtrAccessProof {
    if identities.has_unproven_source(raw) {
        return CheckedMemPtrAccessProof::Unproven;
    }
    if checked_mem_ptr_raw_has_region_identity(identities, pointer_aliases, raw) {
        return CheckedMemPtrAccessProof::RegionIdentity;
    }
    if checked_mem_ptr_raw_is_null_sentinel(pointer_aliases, raw) {
        return CheckedMemPtrAccessProof::NullSentinel;
    }
    CheckedMemPtrAccessProof::Unproven
}

fn checked_mem_ptr_raw_has_region_identity(
    identities: &RawIdentityTable,
    pointer_aliases: &RawPointerAliasTable,
    raw: &Place,
) -> bool {
    raw_and_mem_ptr_view_places(raw).iter().any(|place| {
        pointer_aliases
            .group_for_or_singleton(place)
            .iter()
            .any(|alias| identities.has_region_identity(alias))
    })
}

fn checked_mem_ptr_raw_is_null_sentinel(
    pointer_aliases: &RawPointerAliasTable,
    raw: &Place,
) -> bool {
    raw_and_mem_ptr_view_places(raw).iter().any(|place| {
        pointer_aliases
            .group_for_or_singleton(place)
            .iter()
            .any(|alias| matches!(alias.root, PlaceRoot::I32Constant(value) if value <= 0))
    })
}

fn raw_and_mem_ptr_view_places(raw: &Place) -> Vec<Place> {
    let mut places = Vec::new();
    places.push(raw.clone());
    if !raw.projections.is_empty() {
        let mut ptr = raw.clone();
        ptr.projections.pop();
        places.push(ptr);
    }
    places
}

use alloc::collections::BTreeSet;

use crate::types::{TypeCtx, TypeKind};

use super::initialized_alias::RawCellAddressAliases;
use super::model::{OwnerState, Place, ResourceMatchArm, ResourceMatchPattern};
use super::owner_alias::resolve_owner_alias_place;
use super::owner_raw_view::RawAddressViewTable;
use super::owner_state::OwnerTable;
use super::storage_origin::StorageOriginTable;
use super::variant_name::variant_name_tail;

/// The final wildcard covers the enum variants left by explicit arms. An empty
/// iterator denotes an unreachable arm, while a non-enum has no such partition.
pub(super) fn remaining_enum_patterns<'a>(
    types: &'a TypeCtx,
    scrutinee: &Place,
    arms: &'a [ResourceMatchArm],
) -> Option<impl Iterator<Item = ResourceMatchPattern> + 'a> {
    let ty = types.resolve_named_type_id(scrutinee.ty);
    let base = match types.get_ref(ty) {
        TypeKind::Apply { base, .. } => types.resolve_named_type_id(*base),
        _ => ty,
    };
    let TypeKind::Enum { variants, .. } = types.get_ref(base) else {
        return None;
    };
    let covered: BTreeSet<_> = arms
        .iter()
        .filter_map(|arm| match &arm.pattern {
            ResourceMatchPattern::Variant(name) => Some(variant_name_tail(name)),
            _ => None,
        })
        .collect();
    Some(
        variants
            .iter()
            .filter(move |variant| !covered.contains(variant_name_tail(&variant.name)))
            .map(|variant| ResourceMatchPattern::Variant(variant.name.clone())),
    )
}

/// Retires owner obligations for enum payloads excluded by a selected match arm.
pub(super) fn retire_inactive_enum_payload_owners(
    owners: &mut OwnerTable,
    raw_aliases: &mut RawCellAddressAliases,
    raw_views: &mut RawAddressViewTable,
    storage_origins: &mut StorageOriginTable,
    scrutinee: &Place,
    selected_variant: &str,
) {
    let mut inactive_payloads = owners.sibling_enum_payload_places(scrutinee, selected_variant);
    let resolved_scrutinee = resolve_owner_alias_place(owners, raw_aliases, scrutinee);
    if resolved_scrutinee != *scrutinee {
        for inactive_payload in
            owners.sibling_enum_payload_places(&resolved_scrutinee, selected_variant)
        {
            if !inactive_payloads.contains(&inactive_payload) {
                inactive_payloads.push(inactive_payload);
            }
        }
    }
    for inactive_payload in inactive_payloads {
        owners.set_state(&inactive_payload, OwnerState::NoFreeObligation);
        raw_aliases.clear(&inactive_payload);
        raw_views.clear(&inactive_payload);
        storage_origins.clear(&inactive_payload);
    }
}

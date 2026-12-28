use alloc::vec::Vec;

use super::initialized_alias::RawCellAddressAliases;
use super::model::{OwnerState, Place};
use super::owner_alias::{aliased_owner_descendant_entries, resolve_owner_alias_place};
use super::owner_extent::summarize_owner_storage_extent_for_owner;
use super::owner_state::OwnerTable;
use super::owner_summary_record::{
    owner_source_for_storage, record_conditional_inputs, record_projection_maybe_owner_return,
    record_projection_owner_return, record_root_owner_return,
    OwnerParameterConditionSource, OwnerParameterStorageSource, OwnerProjectionReturnRecorder,
    OwnerProjectionSourceRecorder,
};
use super::place_utils::place_suffix_after_prefix;
use super::summary::{OwnerExtentSummary, OwnerProjectionReturnSummary, OwnerProjectionSource};

pub(super) fn returned_owner_returns_for_value(
    owners: &OwnerTable,
    raw_aliases: &RawCellAddressAliases,
    value: &Place,
    parameter_storage_sources: &[OwnerParameterStorageSource],
    parameter_condition_sources: &[OwnerParameterConditionSource],
) -> (
    Vec<OwnerProjectionReturnSummary>,
    Vec<OwnerProjectionSource>,
) {
    let mut projection_returns = OwnerProjectionReturnRecorder::default();
    let mut returned_sources = OwnerProjectionSourceRecorder::default();
    let mut unused_indices = Vec::new();
    let mut unused_sources = Vec::new();
    let mut unused_return_extents = Vec::new();
    let resolved_value = resolve_owner_alias_place(owners, raw_aliases, value);
    record_returned_owner_returns_under_root(
        owners,
        raw_aliases,
        value,
        parameter_storage_sources,
        parameter_condition_sources,
        &mut projection_returns,
        &mut returned_sources,
        &mut unused_indices,
        &mut unused_sources,
        &mut unused_return_extents,
    );
    if resolved_value != *value {
        record_returned_owner_returns_under_root(
            owners,
            raw_aliases,
            &resolved_value,
            parameter_storage_sources,
            parameter_condition_sources,
            &mut projection_returns,
            &mut returned_sources,
            &mut unused_indices,
            &mut unused_sources,
            &mut unused_return_extents,
        );
    }
    (
        projection_returns.into_entries(),
        returned_sources.into_entries(),
    )
}

#[allow(clippy::too_many_arguments)]
fn record_returned_owner_returns_under_root(
    owners: &OwnerTable,
    raw_aliases: &RawCellAddressAliases,
    root: &Place,
    parameter_storage_sources: &[OwnerParameterStorageSource],
    parameter_condition_sources: &[OwnerParameterConditionSource],
    projection_returns: &mut OwnerProjectionReturnRecorder,
    returned_sources: &mut OwnerProjectionSourceRecorder,
    unused_indices: &mut Vec<usize>,
    unused_sources: &mut Vec<OwnerProjectionSource>,
    unused_return_extents: &mut Vec<super::summary::OwnerParameterReturnExtent>,
) {
    match owners.state(root) {
        Some(OwnerState::Live { storage, .. })
        | Some(OwnerState::MaybeFreed { storage: Some(storage) })
            if record_conditional_inputs(
                owners, storage, parameter_storage_sources, returned_sources,
            ) => {}
        Some(OwnerState::Live { storage, extent }) => {
            if let Some(source) = owner_source_for_storage(storage, parameter_storage_sources) {
                record_root_owner_return(
                    unused_indices,
                    unused_sources,
                    unused_return_extents,
                    returned_sources,
                    source,
                    summarize_owner_storage_extent_for_owner(
                        raw_aliases,
                        parameter_condition_sources,
                        root,
                        &extent,
                    ),
                );
            }
        }
        Some(OwnerState::MaybeFreed {
            storage: Some(storage),
        }) => {
            if let Some(source) = owner_source_for_storage(storage, parameter_storage_sources) {
                record_root_owner_return(
                    unused_indices,
                    unused_sources,
                    unused_return_extents,
                    returned_sources,
                    source,
                    OwnerExtentSummary::Unknown,
                );
            }
        }
        Some(OwnerState::NoFreeObligation | OwnerState::Moved | OwnerState::Freed)
        | Some(OwnerState::Reserved { .. })
        | Some(OwnerState::MaybeFreed { storage: None })
        | None => {}
    }
    for entry in owners.descendant_entries(root) {
        if let Some(suffix) = place_suffix_after_prefix(&entry.place, root) {
            match &entry.state {
                OwnerState::Live { storage, extent } => {
                    record_projection_owner_return(
                        owners,
                        projection_returns,
                        suffix,
                        entry.place.ty,
                        *storage,
                        summarize_owner_storage_extent_for_owner(
                            raw_aliases,
                            parameter_condition_sources,
                            &entry.place,
                            extent,
                        ),
                        parameter_storage_sources,
                        returned_sources,
                    );
                }
                OwnerState::MaybeFreed {
                    storage: Some(storage),
                } => {
                    record_projection_owner_return(
                        owners,
                        projection_returns,
                        suffix,
                        entry.place.ty,
                        *storage,
                        OwnerExtentSummary::Unknown,
                        parameter_storage_sources,
                        returned_sources,
                    );
                }
                // 経路ごとに領域が異なる場合も、戻り値が持ち得る解放義務は残す。
                OwnerState::MaybeFreed { storage: None } => {
                    record_projection_maybe_owner_return(projection_returns, suffix, entry.place.ty);
                }
                OwnerState::NoFreeObligation
                | OwnerState::Reserved { .. }
                | OwnerState::Moved
                | OwnerState::Freed => {}
            }
        }
    }
    for aliased in aliased_owner_descendant_entries(owners, raw_aliases, root) {
        match &aliased.entry.state {
            OwnerState::Live { storage, extent } => {
                record_projection_owner_return(
                    owners,
                    projection_returns,
                    aliased.suffix,
                    aliased.entry.place.ty,
                    *storage,
                    summarize_owner_storage_extent_for_owner(
                        raw_aliases,
                        parameter_condition_sources,
                        &aliased.entry.place,
                        extent,
                    ),
                    parameter_storage_sources,
                    returned_sources,
                );
            }
            OwnerState::MaybeFreed {
                storage: Some(storage),
            } => {
                record_projection_owner_return(
                    owners,
                    projection_returns,
                    aliased.suffix,
                    aliased.entry.place.ty,
                    *storage,
                    OwnerExtentSummary::Unknown,
                    parameter_storage_sources,
                    returned_sources,
                );
            }
            OwnerState::MaybeFreed { storage: None } => {
                record_projection_maybe_owner_return(
                    projection_returns,
                    aliased.suffix,
                    aliased.entry.place.ty,
                );
            }
            OwnerState::NoFreeObligation
            | OwnerState::Reserved { .. }
            | OwnerState::Moved
            | OwnerState::Freed => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;
    use crate::resource::model::PlaceProjection;
    use crate::resource::owner_summary_variant_return::record_variant_projection_returns;
    use crate::resource::summary::OwnerProjectionReturnOwner;
    use crate::types::{EnumVariantInfo, TypeCtx, TypeKind};

    #[test]
    fn an_uncertain_payload_does_not_disappear_when_the_storage_id_is_unknown() {
        let mut types = TypeCtx::new();
        let owner = types.box_ty(types.unit());
        let result = types.register_named(
            "Event".into(),
            TypeKind::Enum {
                is_linear: false,
                name: "Event".into(),
                type_params: Vec::new(),
                variants: vec![
                    EnumVariantInfo { name: "Data".into(), payload: Some(owner) },
                    EnumVariantInfo { name: "Empty".into(), payload: None },
                ],
            },
        );
        let value = Place::local("event".into(), result);
        let suffix = PlaceProjection::EnumPayload { variant: "Data".into() };
        let payload = value.clone().with_projection(suffix.clone(), owner);
        let mut owners = OwnerTable::default();
        owners.set_state(&payload, OwnerState::MaybeFreed { storage: None });
        let (projections, returned) = returned_owner_returns_for_value(
            &owners,
            &RawCellAddressAliases::default(),
            &value,
            &[],
            &[],
        );
        assert!(returned.is_empty());
        assert_eq!(projections.len(), 1);
        assert!(projections[0].returns_maybe_owner);
        assert!(!projections[0].returns_fresh_owner);
        assert_eq!(projections[0].suffix, [suffix]);
        let mut variants = Vec::new();
        for name in ["Empty", "Data"] {
            record_variant_projection_returns(&mut variants, &types, result, name, &projections, &[]);
        }
        assert_eq!(variants.len(), 1);
        assert_eq!(variants[0].variant, "Data");
        assert_eq!(variants[0].owner, OwnerProjectionReturnOwner::Maybe);
    }
}

use alloc::vec::Vec;

use crate::span::Span;

use super::initialized_alias::RawCellAddressAliases;
use super::model::{OwnerState, Place};
use super::owner_alias::resolve_owner_alias_place;
use super::owner_check::ResourceOwnerCheckEngine;
use super::owner_extent::{instantiate_owner_extent_summary, instantiate_summary_type};
use super::owner_raw_view::RawAddressViewTable;
use super::owner_return_apply_extent::apply_returned_owner_extent;
use super::owner_return_apply_place::owner_projection_source_place;
use super::owner_state::OwnerTable;
use super::owner_variant::PendingVariantOwnerEffects;
use super::place_utils::place_with_suffix;
use super::report::ResourceOwnerOperation;
use super::storage_origin::StorageOriginTable;
use super::summary::{OwnerNonOwningRawViewKind, OwnerProjectionSource, OwnerReturnSummary};

impl ResourceOwnerCheckEngine<'_> {
    pub(super) fn apply_owner_return_summary(
        &mut self,
        owners: &mut OwnerTable,
        raw_aliases: &mut RawCellAddressAliases,
        raw_views: &mut RawAddressViewTable,
        storage_origins: &mut StorageOriginTable,
        variant_owner_effects: &mut PendingVariantOwnerEffects,
        output: &Place,
        args: &[Place],
        type_args: &[crate::types::TypeId],
        summary: &OwnerReturnSummary,
        span: Span,
    ) {
        if !self.apply_owner_memory_span_requirements(
            owners,
            raw_aliases,
            raw_views,
            args,
            summary,
            span,
        ) {
            return;
        }
        // 所有権を持たない MemPtr も、列挙値から取り出した後の境界検査で
        // 元の所有者とバイト位置を参照する。
        if crate::resource_primitives::type_is_raw_pointer(self.types, output.ty) {
            for variant in &summary.resolved_parameter_variants {
                if !variant.returns_payload {
                    continue;
                }
                let Some(arg) = args.get(variant.parameter_index) else {
                    continue;
                };
                let source = arg.clone().with_projection(
                    super::model::PlaceProjection::EnumPayload {
                        variant: variant.variant.clone(),
                    },
                    output.ty,
                );
                raw_aliases.copy_alias_if_tracked(&source, output);
                raw_views.copy(&source, output);
                storage_origins.copy_origin(&source, output);
            }
        }
        for marker in &summary.host_size_returns {
            let marker_place = place_with_suffix(output, &marker.suffix, marker.ty);
            raw_aliases.set_host_size_kind(&marker_place, marker.kind);
        }
        for marker in &summary.type_size_returns {
            let marker_place = place_with_suffix(output, &marker.suffix, marker.ty);
            let element_ty =
                instantiate_summary_type(&summary.type_params, type_args, marker.element_ty);
            raw_aliases.set_i32_type_size(&marker_place, element_ty);
        }
        let mut transferred = false;
        for (parameter_index, arg) in summary
            .parameter_indices
            .iter()
            .filter_map(|index| args.get(*index).map(|arg| (*index, arg)))
        {
            let source = OwnerProjectionSource {
                parameter_index,
                suffix: Vec::new(),
                ty: arg.ty,
            };
            variant_owner_effects.materialize_return_owner_for_target(
                self,
                owners,
                raw_aliases,
                raw_views,
                storage_origins,
                arg,
                span,
            );
            if self.try_copy_non_owning_parameter_return(
                owners,
                raw_aliases,
                raw_views,
                storage_origins,
                arg,
                output,
            ) {
                transferred = true;
                break;
            }
            if self.try_copy_parameter_view_return(
                owners,
                raw_aliases,
                raw_views,
                storage_origins,
                arg,
                output,
            ) {
                transferred = true;
                break;
            }
            if self.has_returnable_parameter_owner(owners, raw_aliases, raw_views, arg) {
                if !self.summary_return_extent_requirement_holds(
                    owners,
                    raw_aliases,
                    arg,
                    args,
                    type_args,
                    summary,
                    &source,
                    &summary.consumed_extent_requirements,
                    span,
                ) {
                    continue;
                }
                self.transfer_owner(
                    owners,
                    raw_aliases,
                    raw_views,
                    storage_origins,
                    arg,
                    output,
                    ResourceOwnerOperation::ReturnValue,
                    span,
                );
                apply_returned_owner_extent(
                    self.types,
                    owners,
                    &summary.type_params,
                    type_args,
                    args,
                    output,
                    &source,
                    &summary.parameter_return_extents,
                );
                transferred = true;
                break;
            }
        }
        for source in &summary.parameter_sources {
            if transferred {
                break;
            }
            let Some(source_place) = owner_projection_source_place(args, source) else {
                continue;
            };
            variant_owner_effects.materialize_return_owner_for_target(
                self,
                owners,
                raw_aliases,
                raw_views,
                storage_origins,
                &source_place,
                span,
            );
            if self.try_copy_non_owning_parameter_return(
                owners,
                raw_aliases,
                raw_views,
                storage_origins,
                &source_place,
                output,
            ) {
                transferred = true;
                break;
            }
            if self.try_copy_parameter_view_return(
                owners,
                raw_aliases,
                raw_views,
                storage_origins,
                &source_place,
                output,
            ) {
                transferred = true;
                break;
            }
            if self.has_returnable_parameter_owner(owners, raw_aliases, raw_views, &source_place) {
                if !self.summary_return_extent_requirement_holds(
                    owners,
                    raw_aliases,
                    &source_place,
                    args,
                    type_args,
                    summary,
                    source,
                    &summary.consumed_extent_requirements,
                    span,
                ) {
                    continue;
                }
                self.transfer_owner(
                    owners,
                    raw_aliases,
                    raw_views,
                    storage_origins,
                    &source_place,
                    output,
                    ResourceOwnerOperation::ReturnValue,
                    span,
                );
                apply_returned_owner_extent(
                    self.types,
                    owners,
                    &summary.type_params,
                    type_args,
                    args,
                    output,
                    source,
                    &summary.parameter_return_extents,
                );
                transferred = true;
            }
        }
        if summary.returns_maybe_owner && !transferred {
            owners.set_state(output, OwnerState::MaybeFreed { storage: None });
            raw_aliases.mark(output);
            storage_origins.mark_owned(output);
        } else if summary.returns_fresh_owner && !transferred {
            owners.allocate_with_extent(
                output,
                instantiate_owner_extent_summary(
                    self.types,
                    &summary.type_params,
                    type_args,
                    args,
                    &summary.returns_fresh_owner_extent,
                ),
            );
            raw_aliases.mark(output);
            storage_origins.mark_owned(output);
        }
        for marker in &summary.non_owning_raw_view_returns {
            let marker_place = place_with_suffix(output, &marker.suffix, marker.ty);
            match marker.kind {
                OwnerNonOwningRawViewKind::AliasView => raw_views.mark_non_owning(&marker_place),
                OwnerNonOwningRawViewKind::ProjectionView => {
                    raw_views.mark_non_owning_projection(&marker_place)
                }
            }
        }
        let mut raw_leaves = None;
        for projection in &summary.projection_returns {
            if !self.owner_leaf_projection_cache.contains(
                self.types,
                output.ty,
                &projection.suffix,
                projection.ty,
            ) && !super::owner_summary_i32_leaf::matches_raw_owner_return(
                self.types,
                output,
                projection,
                &mut raw_leaves,
            ) {
                continue;
            }
            let output_projection = place_with_suffix(output, &projection.suffix, projection.ty);
            self.apply_owner_projection_return_summary(
                owners,
                raw_aliases,
                raw_views,
                storage_origins,
                &output_projection,
                args,
                type_args,
                summary,
                projection,
                &summary.consumed_extent_requirements,
                variant_owner_effects,
                span,
            );
        }
        for marker in &summary.projection_markers {
            let marker_place = place_with_suffix(output, &marker.suffix, marker.ty);
            if owners.state(&marker_place).is_none() {
                owners.set_state(&marker_place, OwnerState::NoFreeObligation);
            }
        }
        for marker in &summary.storage_origin_markers {
            let marker_place = place_with_suffix(output, &marker.suffix, marker.ty);
            storage_origins.mark_origin(&marker_place, marker.origin);
        }
        self.consume_owner_summary_parameters(
            owners,
            raw_aliases,
            raw_views,
            storage_origins,
            args,
            type_args,
            summary,
            variant_owner_effects,
            span,
        );
    }

    pub(super) fn has_transferable_owner(
        &self,
        owners: &OwnerTable,
        raw_aliases: &RawCellAddressAliases,
        place: &Place,
    ) -> bool {
        let resolved_place = resolve_owner_alias_place(owners, raw_aliases, place);
        owners.has_transferable_owner(&resolved_place)
    }
}

//! 列挙型の戻り値に到達した経路ごとに、返却した領域と消費した引数を記録する。

use alloc::vec::Vec;

use crate::types::{EnumVariantInfo, TypeCtx, TypeId, TypeKind};

use super::initialized_alias::RawCellAddressAliases;
use super::model::Place;
use super::owner_check::ResourceOwnerCheckEngine;
use super::owner_state::OwnerTable;
use super::owner_summary_consumed::consumed_owner_parameters;
use super::owner_summary_record::{OwnerParameterConditionSource, OwnerParameterStorageSource};
use super::owner_summary_variant_return::record_variant_projection_returns;
use super::owner_summary_variant_return_sources::returned_owner_returns_for_value;
use super::summary::{
    OwnerVariantConsumedExtentRequirement, OwnerVariantParameterIndex,
    OwnerVariantProjectionReturn, OwnerVariantProjectionSource,
};

/// 具体化済みの戻り値から選択肢を読む。関数名や Result 固有の構造には依存しない。
pub(super) fn return_variants(types: &TypeCtx, ty: TypeId) -> &[EnumVariantInfo] {
    let ty = types.resolve_named_type_id(types.resolve_id(ty));
    let base = match types.get_ref(ty) {
        TypeKind::Apply { base, .. } => types.resolve_named_type_id(types.resolve_id(*base)),
        _ => ty,
    };
    match types.get_ref(base) {
        TypeKind::Enum { variants, .. } => variants,
        _ => &[],
    }
}

pub(super) fn record_path_owner_effects(
    index_out: &mut Vec<OwnerVariantParameterIndex>,
    source_out: &mut Vec<OwnerVariantProjectionSource>,
    extent_out: &mut Vec<OwnerVariantConsumedExtentRequirement>,
    return_out: Option<&mut Vec<OwnerVariantProjectionReturn>>,
    path_engine: &ResourceOwnerCheckEngine<'_>,
    path_owners: &OwnerTable,
    path_raw_aliases: &RawCellAddressAliases,
    path_value: &Place,
    variant: &str,
    parameter_storage_sources: &[OwnerParameterStorageSource],
    parameter_condition_sources: &[OwnerParameterConditionSource],
) {
    let (projection_returns, returned_sources) = returned_owner_returns_for_value(
        path_owners,
        path_raw_aliases,
        path_value,
        parameter_storage_sources,
        parameter_condition_sources,
    );
    let pending = return_out.is_none();
    let ambiguous_return_sources = match return_out {
        Some(out) => record_variant_projection_returns(
            out,
            path_engine.types,
            path_value.ty,
            variant,
            &projection_returns,
            parameter_storage_sources,
        ),
        None => Vec::new(),
    };
    // 返却専用の整数は、呼び出しの結果を確定するまで消費とみなさない。
    // ここで消費すると、再帰呼び出しのたびに返却元を失う。
    let (indices, sources) = consumed_owner_parameters(
        path_owners,
        parameter_storage_sources.iter().filter(|entry| !pending || !entry.return_only),
        &returned_sources,
    );
    let extent_requirements = super::owner_extent::summarize_consumed_extent_requirements(
        path_raw_aliases,
        parameter_storage_sources,
        parameter_condition_sources,
        &path_engine.owner_extent_requirements,
        &indices,
        &sources,
    );
    let variant = super::variant_name::normalize_variant_name(variant);
    for parameter_index in indices {
        push_unique_variant_parameter_index(
            index_out,
            OwnerVariantParameterIndex {
                variant: variant.clone(),
                parameter_index,
            },
        );
    }
    for source in sources {
        push_unique_variant_projection_source(
            source_out,
            OwnerVariantProjectionSource {
                variant: variant.clone(),
                source,
            },
        );
    }
    for source in ambiguous_return_sources {
        push_unique_variant_projection_source(
            source_out,
            OwnerVariantProjectionSource {
                variant: variant.clone(),
                source,
            },
        );
    }
    for requirement in extent_requirements {
        push_or_merge_variant_extent_requirement(
            extent_out,
            OwnerVariantConsumedExtentRequirement {
                variant: variant.clone(),
                owner: requirement.owner,
                extent: requirement.extent,
                operation: requirement.operation,
            },
        );
    }
}

fn push_unique_variant_parameter_index(
    out: &mut Vec<OwnerVariantParameterIndex>,
    entry: OwnerVariantParameterIndex,
) {
    if !out.iter().any(|existing| existing == &entry) {
        out.push(entry);
    }
}

fn push_unique_variant_projection_source(
    out: &mut Vec<OwnerVariantProjectionSource>,
    entry: OwnerVariantProjectionSource,
) {
    if !out.iter().any(|existing| existing == &entry) {
        out.push(entry);
    }
}

fn push_or_merge_variant_extent_requirement(
    out: &mut Vec<OwnerVariantConsumedExtentRequirement>,
    entry: OwnerVariantConsumedExtentRequirement,
) {
    if let Some(existing) = out.iter_mut().find(|existing| {
        existing.variant == entry.variant
            && existing.owner == entry.owner
            && existing.operation == entry.operation
    }) {
        existing.extent = super::owner_extent::merge_owner_extent_summaries(
            existing.extent.clone(),
            entry.extent,
        );
        return;
    }
    out.push(entry);
}

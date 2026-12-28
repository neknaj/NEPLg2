use alloc::vec::Vec;

use crate::types::TypeCtx;

use super::initialized_summary_variant_type::return_type_may_have_variant_param_summary;
use super::model::{Place, ResourceFunction, ResourceOp};
use super::owner_check::ResourceOwnerCheckEngine;
use super::owner_control::OwnerMatchPathState;
use super::owner_summary_parameters::track_scalar_parameters;
use super::owner_summary_record::{OwnerParameterConditionSource, OwnerParameterStorageSource};
use super::owner_summary_variant_paths::collect_variant_consumed_owner_parameters_from_nested_return;
use super::owner_summary_variant_payload_conditions::OwnerVariantPayloadConditionAccumulator;
use super::owner_summary_variant_profile::OwnerVariantReturnProfile;
use super::report::ResourceOwnerCheckDeferred;
use super::summary::{
    OwnerHostSizeReturn, OwnerReturnSummaryIndex, OwnerTypeSizeReturn, OwnerVariantCondition,
    OwnerVariantConsumedExtentRequirement, OwnerVariantParameterIndex,
    OwnerVariantProjectionReturn, OwnerVariantProjectionSource,
};

#[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
std::thread_local! {
    pub(super) static VARIANT_RETURN_REPLAYS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

pub(super) fn collect_variant_consumed_owner_parameters_from_return(
    index_out: &mut Vec<OwnerVariantParameterIndex>,
    source_out: &mut Vec<OwnerVariantProjectionSource>,
    extent_out: &mut Vec<OwnerVariantConsumedExtentRequirement>,
    condition_out: &mut Vec<OwnerVariantCondition>,
    payload_condition_out: &mut OwnerVariantPayloadConditionAccumulator,
    function: &ResourceFunction,
    types: &TypeCtx,
    summaries: &OwnerReturnSummaryIndex<'_>,
    parameter_storage_sources: &[OwnerParameterStorageSource],
    parameter_condition_sources: &[OwnerParameterConditionSource],
    ops: &[ResourceOp],
    return_value: &Place,
    host_size_out: &mut Vec<OwnerHostSizeReturn>,
    type_size_out: &mut Vec<OwnerTypeSizeReturn>,
    return_out: &mut Vec<OwnerVariantProjectionReturn>,
) -> OwnerVariantReturnProfile {
    let mut profile = OwnerVariantReturnProfile::new(function.name.as_str());
    // 通常の所有権検査で得た状態とは別に、戻り値自体の列挙子ごとに経路を再生する。
    // 構造体の内部の列挙型や、引数の match で判明した列挙子は別の要約で扱う。
    if !return_type_may_have_variant_param_summary(types, return_value.ty) {
        payload_condition_out.observe_unknown_path();
        return profile;
    }
    #[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
    VARIANT_RETURN_REPLAYS.with(|count| count.set(count.get() + 1));
    let engine = ResourceOwnerCheckEngine {
        function: function.name.as_str(),
        types,
        summaries,
        diagnostics: Vec::new(),
        deferred: ResourceOwnerCheckDeferred::default(),
        owner_extent_requirements: Vec::new(),
        memory_span_requirements: Vec::new(),
        params: &function.params,
        owner_leaf_projection_cache: Default::default(),
    };
    let mut state = OwnerMatchPathState::default();
    for source in parameter_storage_sources {
        state.owners.allocate(&source.place);
        state.raw_aliases.mark(&source.place);
        state.storage_origins.mark_owned(&source.place);
    }
    track_scalar_parameters(types, &mut state.owners, parameter_storage_sources);

    let _ = collect_variant_consumed_owner_parameters_from_nested_return(
        index_out,
        source_out,
        extent_out,
        condition_out,
        payload_condition_out,
        &engine,
        state,
        parameter_storage_sources,
        parameter_condition_sources,
        ops,
        return_value,
        host_size_out,
        type_size_out,
        return_out,
        &mut profile,
        0,
    )
    .state;
    profile
}

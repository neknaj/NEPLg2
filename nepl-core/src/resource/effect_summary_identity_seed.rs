use alloc::vec::Vec;

use super::effect_return_summary_filter::raw_identity_return_projection_requires_summary;
use super::effect_summary::RawIdentityReturnSummaryIndex;
use super::effect_summary_seed::{parameter_summary_seed_places, ParameterReturnSummaries};
use super::model::{Place, ResourceFunction};
use super::place_utils::place_suffix_after_prefix;
use crate::types::TypeCtx;

pub(super) fn parameter_identity_summary_seed_places(
    function: &ResourceFunction,
    parameter: &Place,
    summaries: &RawIdentityReturnSummaryIndex<'_>,
    types: Option<&TypeCtx>,
) -> Vec<Place> {
    parameter_summary_seed_places(
        function,
        parameter,
        types,
        ParameterReturnSummaries::Identity(summaries),
    )
}

pub(super) fn summary_seed_can_carry_raw_identity(
    types: Option<&TypeCtx>,
    parameter: &Place,
    seed: &Place,
) -> bool {
    let Some(types) = types else {
        return true;
    };
    raw_identity_seed_type_can_escape(types, seed)
        || (place_suffix_after_prefix(seed, parameter).is_some()
            && raw_identity_seed_type_can_escape(types, parameter))
}

fn raw_identity_seed_type_can_escape(types: &TypeCtx, place: &Place) -> bool {
    raw_identity_return_projection_requires_summary(Some(types), place, &[], place.ty)
}

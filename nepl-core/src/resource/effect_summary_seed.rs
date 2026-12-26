use alloc::vec::Vec;

use super::effect_summary::{
    ParameterReturn, RawIdentityReturnSummaryIndex, RawPointerReturnSummaryIndex,
};
use super::effect_summary_seed_alias::ParameterSeedAliases;
use super::effect_summary_seed_walk::collect_parameter_descendant_places;
use super::model::{Place, ResourceFunction, ResourceTerminator};
use super::place_utils::push_unique_place;
use crate::types::TypeCtx;

/// 由来とポインタの別名は独立に解析し、仮引数と戻り値の対応を同じ手順で調べる。
#[derive(Clone, Copy)]
pub(super) enum ParameterReturnSummaries<'a> {
    Identity(&'a RawIdentityReturnSummaryIndex<'a>),
    Pointer(&'a RawPointerReturnSummaryIndex<'a>),
}

impl<'a> ParameterReturnSummaries<'a> {
    pub(super) fn get(self, name: &str) -> &'a [ParameterReturn] {
        match self {
            Self::Identity(index) => index
                .get(name)
                .map(|summary| summary.parameter_returns.as_slice()),
            Self::Pointer(index) => index
                .get(name)
                .map(|summary| summary.parameter_returns.as_slice()),
        }
        .unwrap_or_default()
    }
}

pub(super) fn parameter_summary_seed_places(
    function: &ResourceFunction,
    parameter: &Place,
    types: Option<&TypeCtx>,
    calls: ParameterReturnSummaries<'_>,
) -> Vec<Place> {
    let mut places = Vec::new();
    let mut aliases = ParameterSeedAliases::new(parameter, types, calls);
    push_unique_place(&mut places, parameter);
    for block in &function.blocks {
        collect_parameter_descendant_places(&block.ops, &mut aliases, &mut places);
        if let ResourceTerminator::Return {
            value: Some(value), ..
        } = &block.terminator
        {
            aliases.collect_sources(value, &mut places);
        }
    }
    places.sort();
    places
}

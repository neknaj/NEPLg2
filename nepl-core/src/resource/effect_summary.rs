use alloc::string::String;
use alloc::vec::Vec;

use super::effect_identity::RawIdentityOrigin;
use super::model::{Place, PlaceProjection};
use super::place_utils::place_with_checked_suffix;
use super::summary_index::{FunctionSummary, SummaryIndex};
use crate::span::Span;
use crate::types::TypeCtx;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawIdentityReturnSummary {
    pub(super) function: String,
    pub(super) parameter_returns: Vec<ParameterReturn>,
    pub(super) internal_alloc_returns: Vec<RawIdentityReturnProjection>,
}

/// 仮引数内の位置と、それを返す戻り値内の位置の対応。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ParameterReturn {
    pub(super) parameter_index: usize,
    pub(super) source_projections: Vec<PlaceProjection>,
    pub(super) source_ty: crate::types::TypeId,
    pub(super) return_projections: Vec<PlaceProjection>,
    pub(super) return_ty: crate::types::TypeId,
}

impl ParameterReturn {
    /// 呼び出し側の型で両方の射影を解決する。適用できない射影からは由来を推定しない。
    pub(super) fn resolve(
        &self,
        types: Option<&TypeCtx>,
        args: &[Place],
        output: &Place,
    ) -> Option<(Place, Place)> {
        let input = args.get(self.parameter_index)?;
        let source =
            place_with_checked_suffix(types, input, &self.source_projections, self.source_ty)?;
        let target =
            place_with_checked_suffix(types, output, &self.return_projections, self.return_ty)?;
        Some((source, target))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawIdentityReturnProjection {
    pub(super) projections: Vec<PlaceProjection>,
    pub(super) ty: crate::types::TypeId,
    pub(super) return_span: Span,
    pub(super) origins: Vec<RawIdentityOrigin>,
}

pub(super) type RawIdentityReturnSummaryIndex<'a> = SummaryIndex<'a, RawIdentityReturnSummary>;

impl FunctionSummary for RawIdentityReturnSummary {
    fn function_name(&self) -> &str {
        &self.function
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawPointerReturnSummary {
    pub(super) function: String,
    pub(super) parameter_returns: Vec<ParameterReturn>,
}

pub(super) type RawPointerReturnSummaryIndex<'a> = SummaryIndex<'a, RawPointerReturnSummary>;

impl FunctionSummary for RawPointerReturnSummary {
    fn function_name(&self) -> &str {
        &self.function
    }
}

extern crate alloc;

use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId};

use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, PlaceProjection, ResourceLocal, ResourceOffset};
use super::owner_extent_summary::instantiate_summary_type;
use super::summary_projection::{
    instantiate_summary_suffix_on_base_with_types, summary_projection_for_params, SummaryOffset,
    SummaryProjection,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RawCellReleaseRequirementKind {
    Store,
    Dealloc,
    Realloc,
    Fill,
    BulkDestination,
    BulkSource,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawCellReleaseParamRequirement {
    pub(super) param_index: usize,
    pub(super) suffix: Vec<SummaryProjection>,
    pub(super) ty: TypeId,
    pub(super) kind: RawCellReleaseRequirementKind,
    /// 単一の型付き書き込みに限り、競合するバイト範囲を要素幅で限定する。
    pub(super) access_ty: Option<TypeId>,
}

/// 解放前の検査は書き込み先の候補をすべて含む。変位の由来が局所変数に
/// 限られる場合も要件を残し、同一領域内の全要素と競合し得るものとする。
pub(super) fn release_suffix(
    types: &TypeCtx,
    params: &[ResourceLocal],
    aliases: &RawCellAddressAliases,
    suffix: &[PlaceProjection],
    typed_store: bool,
) -> Vec<SummaryProjection> {
    suffix.iter().map(|projection| {
        // 一括操作は開始位置だけでは終端を決定できない。変位を実引数で
        // 絞り込むのは、格納する型からアクセス幅も得られる場合に限る。
        if !typed_store && matches!(projection, PlaceProjection::StorageOffset(offset)
            if !matches!(offset, ResourceOffset::Known(_)))
        {
            return SummaryProjection::StorageOffset(SummaryOffset::Unknown);
        }
        let projected = summary_projection_for_params(params, Some(types), Some(aliases), projection);
        match projected {
            Some(SummaryProjection::StorageOffset(
                SummaryOffset::Symbolic { ref place }
                | SummaryOffset::ScaledSymbolic { ref place, .. }
                | SummaryOffset::Offset { ref place, .. }
                | SummaryOffset::ScaledOffset { ref place, .. },
            )) if params.get(place.parameter_index).is_none_or(|param| param.mutable) => {
                SummaryProjection::StorageOffset(SummaryOffset::Unknown)
            }
            Some(step) => step,
            None => SummaryProjection::StorageOffset(SummaryOffset::Unknown),
        }
    }).collect()
}

impl RawCellReleaseParamRequirement {
    pub(super) fn address(
        &self,
        types: &TypeCtx,
        aliases: &RawCellAddressAliases,
        args: &[Place],
        type_params: &[TypeId],
        type_args: &[TypeId],
        base: &Place,
    ) -> Place {
        instantiate_summary_suffix_on_base_with_types(
            types,
            args,
            Some(aliases),
            base,
            &self.suffix,
            instantiate_summary_type(type_params, type_args, self.ty),
        ).unwrap_or_else(|| base.clone())
    }
}

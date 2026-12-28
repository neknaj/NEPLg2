extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use crate::types::TypeId;

use super::initialized_summary_condition::RawCellValueCondition;
use super::summary_projection::SummaryProjection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawCellInitializationVariantParamCell {
    pub(super) variant: String,
    pub(super) param_index: usize,
    pub(super) suffix: Vec<SummaryProjection>,
    pub(super) ty: TypeId,
    pub(super) holds_raw_address: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct RawCellInitializationVariantParamRequirement {
    /// 特定の列挙子を返す経路だけで読み出す場合に、その列挙子を保持する。
    pub(super) variant: Option<String>,
    pub(super) guards: Vec<super::initialized_summary_read_guard::ReadGuard>,
    /// 単一セルなら None、上限のある可変位置なら基底から必要なバイト数。
    pub(super) byte_count: Option<super::initialized_summary_read_range::ReadByteCount>,
    pub(super) param_index: usize,
    pub(super) suffix: Vec<SummaryProjection>,
    pub(super) ty: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawCellInitializationVariantCondition {
    pub(super) variant: String,
    pub(super) conditions: Vec<RawCellInitializationVariantValueCondition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawCellInitializationVariantValueCondition {
    pub(super) param_index: usize,
    pub(super) suffix: Vec<SummaryProjection>,
    pub(super) ty: TypeId,
    pub(super) condition: RawCellValueCondition,
}

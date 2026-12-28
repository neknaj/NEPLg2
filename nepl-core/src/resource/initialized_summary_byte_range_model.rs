extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use crate::types::TypeId;

use super::cell_state_raw_range::InitializedRawRangeUnit;
use super::summary_projection::SummaryProjection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawCellInitializationReturnByteRange {
    pub(super) address_suffix: Vec<SummaryProjection>,
    pub(super) address_ty: TypeId,
    pub(super) count: RawCellInitializationReturnCount,
    /// この所有領域と組になる戻り値の長さが、存在する全経路で 0 以上である。
    pub(super) count_nonnegative: bool,
    pub(super) unit: InitializedRawRangeUnit,
    pub(super) ty: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RawCellInitializationReturnCount {
    ReturnValueProjection {
        suffix: Vec<SummaryProjection>,
        ty: TypeId,
    },
    KnownI32 {
        value: i32,
        ty: TypeId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawCellInitializationParamByteRange {
    pub(super) address_param_index: usize,
    pub(super) address_suffix: Vec<SummaryProjection>,
    pub(super) address_ty: TypeId,
    pub(super) count: RawCellInitializationParamCount,
    pub(super) unit: InitializedRawRangeUnit,
    pub(super) ty: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RawCellInitializationParamCount {
    /// 選択された列挙子の i32 値が、その引数に書き込まれたバイト数を表す。
    /// 列挙子ごとの要約だけに使用する。
    VariantPayloadI32,
    ParamProjection {
        param_index: usize,
        suffix: Vec<SummaryProjection>,
        ty: TypeId,
    },
    KnownI32 {
        value: i32,
        ty: TypeId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawCellInitializationVariantParamByteRange {
    pub(super) variant: String,
    pub(super) address_param_index: usize,
    pub(super) address_suffix: Vec<SummaryProjection>,
    pub(super) address_ty: TypeId,
    pub(super) count: RawCellInitializationParamCount,
    pub(super) unit: InitializedRawRangeUnit,
    pub(super) ty: TypeId,
}

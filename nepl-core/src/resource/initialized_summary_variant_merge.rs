extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use super::initialized_summary::{
    RawCellInitializationFunctionSummary, RawCellInitializationParamCell,
};
use super::initialized_summary_byte_range_model::{
    RawCellInitializationParamByteRange, RawCellInitializationVariantParamByteRange,
};
use super::initialized_summary_variant_model::{
    RawCellInitializationVariantCondition, RawCellInitializationVariantParamCell,
    RawCellInitializationVariantParamRequirement,
};
use super::variant_name::normalize_variant_name;

mod payload_count;
mod returned_payload;

pub(super) use returned_payload::ReturnedPayload;

struct VariantWrites {
    variant: String,
    cells: Vec<RawCellInitializationParamCell>,
    ranges: Vec<RawCellInitializationParamByteRange>,
    returned: Vec<ReturnedPayload>,
}

/// 同じバリアントを返す全経路で成立する初期化だけを呼び出し元に伝える。
/// 読み出しの事前条件は、いずれかの経路で必要なら保持する。
#[derive(Default)]
pub(super) struct VariantReturnFacts {
    writes: Vec<VariantWrites>,
    counted: Vec<(String, Vec<RawCellInitializationVariantParamByteRange>)>,
    pub(super) requirements: Vec<RawCellInitializationVariantParamRequirement>,
    pub(super) conditions: Vec<RawCellInitializationVariantCondition>,
    has_unknown_return: bool,
}

impl VariantReturnFacts {
    pub(super) fn merge_path(
        &mut self,
        variant: &str,
        cells: Vec<RawCellInitializationParamCell>,
        ranges: Vec<RawCellInitializationParamByteRange>,
        returned: ReturnedPayload,
    ) {
        let variant = normalize_variant_name(variant);
        if let Some(common) = self.writes.iter_mut().find(|path| path.variant == variant) {
            common.cells.retain(|cell| cells.contains(cell));
            common.ranges.retain(|range| ranges.contains(range));
            common.returned.push(returned);
        } else {
            // 書き込みがない最初の経路も、空の共通部分として記録する。
            self.writes.push(VariantWrites {
                variant,
                cells,
                ranges,
                returned: alloc::vec![returned],
            });
        }
    }

    pub(super) fn record_unknown_return(&mut self) {
        self.has_unknown_return = true;
    }

    pub(super) fn finish(self, summary: &mut RawCellInitializationFunctionSummary) {
        summary.variant_required_param_cells = self.requirements;
        // 未確定の戻り値はどのバリアントにもなり得る。全経路に共通する
        // 初期化は、バリアントに依存しない引数の要約が別途保持する。
        if self.has_unknown_return {
            return;
        }
        summary.variant_conditions = self.conditions;
        for (_, ranges) in self.counted {
            summary.variant_param_byte_ranges.extend(ranges);
        }
        for path in self.writes {
            ReturnedPayload::merge(&path.returned, summary);
            for cell in path.cells {
                summary
                    .variant_param_cells
                    .push(RawCellInitializationVariantParamCell {
                        variant: path.variant.clone(),
                        param_index: cell.param_index,
                        suffix: cell.suffix,
                        ty: cell.ty,
                        holds_raw_address: cell.holds_raw_address,
                    });
            }
            for range in path.ranges {
                summary.variant_param_byte_ranges.push(
                    RawCellInitializationVariantParamByteRange {
                        variant: path.variant.clone(),
                        address_param_index: range.address_param_index,
                        address_suffix: range.address_suffix,
                        address_ty: range.address_ty,
                        count: range.count,
                        unit: range.unit,
                        ty: range.ty,
                    },
                );
            }
        }
    }
}

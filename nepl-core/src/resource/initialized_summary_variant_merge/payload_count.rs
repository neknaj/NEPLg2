//! 列挙子に格納したバイト数と、関数が引数に書き込んだ範囲を対応付ける。
//! 列挙子の値が 0 の経路は空の範囲を保証する。他の経路では書き込みの証明を要する。
use alloc::vec::Vec;

use super::{normalize_variant_name, RawCellInitializationVariantParamByteRange, VariantReturnFacts};
use crate::resource::cell_state::CellTable;
use crate::resource::cell_state_raw_range::InitializedRawRangeUnit;
use crate::resource::initialized::ResourceCheckEngine;
use crate::resource::initialized_alias::RawCellAddressAliases;
use crate::resource::initialized_summary_byte_range_model::RawCellInitializationParamCount;
use crate::resource::initialized_summary_param_byte_ranges::collect_param_value_suffixes;
use crate::resource::initialized_summary_read_guard::Operand;
use crate::resource::model::{AggregateKind, I32ValueCondition, Place, ResourceLocal, ResourceOp};
use crate::resource::place_utils::enum_payload_type;
use crate::types::TypeCtx;

impl VariantReturnFacts {
    pub(in crate::resource) fn record_payload_count(
        &mut self,
        engine: &ResourceCheckEngine<'_>,
        cells: &CellTable,
        aliases: &RawCellAddressAliases,
        params: &[ResourceLocal],
        constructor: &ResourceOp,
    ) {
        let ResourceOp::Construct {
            output, kind: AggregateKind::Enum { variant, .. }, inputs, ..
        } = constructor else { return };
        let types = engine.types;
        if enum_payload_type(types, output.ty, variant) != Some(types.i32()) {
            return;
        }
        let variant = normalize_variant_name(variant);
        let path = match inputs.as_slice() {
            [payload] if types.resolve_id(payload.ty) == types.i32() => {
                let value = engine.raw_init_summaries.read_inputs(engine.function)
                    .and_then(|input| input.operand(payload));
                if value == Some(Operand::Literal(0)) {
                    return;
                }
                payload_ranges(types, cells, aliases, params, payload, &variant)
            }
            _ => Vec::new(),
        };
        if let Some((_, common)) = self.counted.iter_mut().find(|(tag, _)| *tag == variant) {
            common.retain(|prior| path.contains(prior));
        } else {
            self.counted.push((variant, path));
        }
    }
}

/// 書き込み時の長さと戻り値が同じ整数であることを照合する。
/// 近接したセルや長さの上限だけが一致する場合、初期化を保証しない。
fn payload_ranges(
    types: &TypeCtx,
    cells: &CellTable,
    aliases: &RawCellAddressAliases,
    params: &[ResourceLocal],
    payload: &Place,
    variant: &str,
) -> Vec<RawCellInitializationVariantParamByteRange> {
    let mut out = Vec::new();
    if cells.initialized_raw_byte_ranges().is_empty()
        || !aliases.i32_condition_is_known_true(payload, I32ValueCondition::NonNegative)
    {
        return out;
    }
    let count = aliases.canonicalize_scalar(payload);
    for range in cells.initialized_raw_byte_ranges() {
        if range.unit() != InitializedRawRangeUnit::Bytes
            || types.resolve_id(range.count().ty) != types.i32()
            || aliases.canonicalize_scalar(range.count()) != count
        {
            continue;
        }
        let addresses = collect_param_value_suffixes(types, aliases, range.address(), params);
        for (address_param_index, address_suffix, address_ty) in addresses {
            let fact = RawCellInitializationVariantParamByteRange {
                variant: variant.into(),
                address_param_index,
                address_suffix,
                address_ty,
                count: RawCellInitializationParamCount::VariantPayloadI32,
                unit: InitializedRawRangeUnit::Bytes,
                ty: range.ty(),
            };
            if !out.contains(&fact) {
                out.push(fact);
            }
        }
    }
    out
}

//! 入れ子の列挙型では、値が存在する経路だけがその値の初期化を保証する。
//! 列挙子を特定できない経路も含めて、同じ格納場所に到達する全経路の共通部分を取る。

use alloc::string::String;
use alloc::vec::Vec;

use crate::resource::cell_state::CellTable;
use crate::resource::initialized_alias::RawCellAddressAliases;
use crate::resource::initialized_summary::{
    RawCellInitializationFunctionSummary, RawCellInitializationReturnCell,
};
use crate::resource::initialized_summary_byte_range_model::{
    RawCellInitializationReturnByteRange, RawCellInitializationReturnCount,
};
use crate::resource::initialized_summary_cells::{
    collect_return_initialized_raw_cells, summarize_initialized_suffix,
};
use crate::resource::initialized_summary_return_byte_ranges::collect_return_initialized_raw_byte_ranges;
use crate::resource::initialized_variant::PendingVariantRawCellInitializations;
use crate::resource::model::{Place, ResourceLocal};
use crate::resource::summary_projection::SummaryProjection;
use crate::resource::variant_name::variant_names_match;
use crate::types::TypeCtx;

#[derive(Default)]
pub(in crate::resource) struct ReturnedPayload {
    variants: Vec<(Vec<SummaryProjection>, String)>,
    zero_counts: Vec<Vec<SummaryProjection>>,
    cells: Vec<RawCellInitializationReturnCell>,
    ranges: Vec<RawCellInitializationReturnByteRange>,
}

fn belongs_to(path: &[SummaryProjection], variant: &str) -> bool {
    matches!(path.first(), Some(SummaryProjection::EnumPayload { variant: tag })
        if variant_names_match(tag, variant))
}

impl ReturnedPayload {
    pub(in crate::resource) fn collect(
        types: &TypeCtx,
        params: &[ResourceLocal],
        cells: &CellTable,
        aliases: &RawCellAddressAliases,
        variants: &PendingVariantRawCellInitializations,
        returned: &Place,
        variant: &str,
    ) -> Self {
        let mut payload = Self::default();
        for (place, tag) in variants.concrete_results() {
            let Some(suffix) = place.suffix_after(returned) else {
                continue;
            };
            if let Some(path) = summarize_initialized_suffix(types, params, aliases, suffix) {
                if belongs_to(&path, variant) && path.iter().all(is_value_projection) {
                    payload.variants.push((path, tag.into()));
                }
            }
        }
        collect_return_initialized_raw_cells(
            &mut payload.cells, types, params, cells, aliases, returned,
        );
        payload.cells.retain(|cell| belongs_to(&cell.suffix, variant));
        if !cells.initialized_raw_byte_ranges().is_empty() {
            collect_return_initialized_raw_byte_ranges(
                &mut payload.ranges, types, params, cells, aliases, returned,
            );
            payload.ranges.retain(|range| {
                belongs_to(&range.address_suffix, variant) && match &range.count {
                    RawCellInitializationReturnCount::KnownI32 { .. } => true,
                    RawCellInitializationReturnCount::ReturnValueProjection { suffix, .. } => {
                        belongs_to(suffix, variant) && compatible_count(&range.address_suffix, suffix)
                    }
                }
            });
        }
        payload.record_lengths(types, params, aliases, returned, variant);
        payload
    }

    /// 長さを定数で返す経路も、同じフィールドで計数する区間に対応させる。
    /// 空の経路では長さ 0 の射影だけが成立し、ほかの長さは保証しない。
    fn record_lengths(
        &mut self,
        types: &TypeCtx,
        params: &[ResourceLocal],
        aliases: &RawCellAddressAliases,
        returned: &Place,
        variant: &str,
    ) {
        let limit = self.ranges.len();
        for place in aliases.i32_facts.constant_candidates() {
            let Some(suffix) = place.suffix_after(returned) else { continue };
            if types.resolve_id(place.ty) != types.i32() {
                continue;
            }
            let Some(n) = aliases.direct_i32_value(place) else { continue };
            let Some(path) = summarize_initialized_suffix(types, params, aliases, suffix) else {
                continue;
            };
            if !belongs_to(&path, variant) || !path.iter().all(is_value_projection) {
                continue;
            }
            if n == 0 {
                if !self.zero_counts.contains(&path) {
                    self.zero_counts.push(path);
                }
                continue;
            }
            for index in 0..limit {
                let range = &self.ranges[index];
                let RawCellInitializationReturnCount::KnownI32 { value, .. } = range.count else {
                    continue;
                };
                if n < 0 || n > value || !compatible_count(&range.address_suffix, &path) {
                    continue;
                }
                let mut projected = range.clone();
                projected.count = RawCellInitializationReturnCount::ReturnValueProjection {
                    suffix: path.clone(), ty: place.ty,
                };
                if !self.ranges.contains(&projected) {
                    self.ranges.push(projected);
                }
            }
        }
    }

    fn excludes(&self, path: &[SummaryProjection]) -> bool {
        self.variants.iter().any(|(prefix, tag)| {
            path.starts_with(prefix) && matches!(
                path.get(prefix.len()),
                Some(SummaryProjection::EnumPayload { variant }) if !variant_names_match(variant, tag)
            )
        })
    }

    pub(super) fn merge(paths: &[Self], summary: &mut RawCellInitializationFunctionSummary) {
        for path in paths {
            for cell in &path.cells {
                if !summary.return_cells.contains(cell) && paths.iter().all(|other| {
                    other.cells.contains(cell) || other.excludes(&cell.suffix)
                }) {
                    summary.return_cells.push(cell.clone());
                }
            }
            for range in &path.ranges {
                if !summary.return_byte_ranges.contains(range) && paths.iter().all(|other| {
                    other.ranges.contains(range) || other.excludes(&range.address_suffix)
                        || matches!(&range.count,
                            RawCellInitializationReturnCount::ReturnValueProjection { suffix, .. }
                            if other.zero_counts.contains(suffix))
                }) {
                    summary.return_byte_ranges.push(range.clone());
                }
            }
        }
    }
}

fn is_value_projection(step: &SummaryProjection) -> bool {
    matches!(step, SummaryProjection::Field { .. } | SummaryProjection::TupleField { .. }
        | SummaryProjection::EnumPayload { .. })
}

/// 長さを読み出すために必要な列挙子は、アドレスを選んだ時点で確定している必要がある。
fn compatible_count(address: &[SummaryProjection], count: &[SummaryProjection]) -> bool {
    count.iter().enumerate().all(|(i, step)| {
        !matches!(step, SummaryProjection::EnumPayload { .. }) || address.starts_with(&count[..=i])
    })
}

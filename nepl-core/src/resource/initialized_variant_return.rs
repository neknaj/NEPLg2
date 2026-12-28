//! 末尾の呼び出し結果を引き継ぐ関数の初期化条件。
//! 呼び出しの失敗時や、結果を破棄した経路には成功時の書き込みを伝えない。

use alloc::collections::BTreeSet;
use alloc::vec::Vec;

use super::PendingVariantRawCellInitializations;
use crate::resource::cell_state::CellTable;
use crate::resource::initialized_alias::RawCellAddressAliases;
use crate::resource::initialized_summary_param_byte_ranges::collect_param_initialized_raw_byte_ranges;
use crate::resource::initialized_summary_param_cells::collect_param_initialized_raw_cells;
use crate::resource::initialized_summary_variant_merge::VariantReturnFacts;
use crate::resource::model::{
    Place, ResourceCallTarget, ResourceFunction, ResourceMatchPattern, ResourceOp,
};
use crate::types::TypeCtx;

impl PendingVariantRawCellInitializations {
    /// 呼び出し結果に属する条件だけを、その列挙子で照合した場合と同じ規則で解釈する。
    /// 初期化に必要な読み出しは呼び出し位置で既に収集済みである。
    pub(in crate::resource) fn forward_return_writes(
        &self,
        facts: &mut VariantReturnFacts,
        types: &TypeCtx,
        cells: &CellTable,
        aliases: &RawCellAddressAliases,
        function: &ResourceFunction,
        value: &Place,
        recursive_targets: &[&str],
    ) -> bool {
        let [block] = function.blocks.as_slice() else { return false };
        if self.entries.is_empty() && self.byte_ranges.is_empty() {
            return false;
        }
        let Some(target) = returned_call(&block.ops, value) else { return false };
        if recursive_targets.contains(&target) {
            return false;
        }
        let variants = self.entries.iter()
            .map(|entry| (&entry.result, &entry.variant))
            .chain(self.byte_ranges.iter().map(|range| (&range.result, &range.variant)))
            .filter_map(|(result, variant)| (result == value).then_some(variant))
            .collect::<BTreeSet<_>>();
        if variants.is_empty() {
            return false;
        }
        for variant in variants {
            let pattern = ResourceMatchPattern::Variant(variant.clone());
            if !self.match_arm_reachable(value, &pattern) {
                continue;
            }
            let mut selected = cells.clone();
            let mut selected_aliases = aliases.clone();
            self.apply_match_arm(types, &mut selected, &mut selected_aliases, value, &pattern);
            let mut writes = Vec::new();
            let mut ranges = Vec::new();
            collect_param_initialized_raw_cells(
                &mut writes, types, &selected, &selected_aliases, &function.params,
            );
            collect_param_initialized_raw_byte_ranges(
                &mut ranges, types, &selected, &selected_aliases, &function.params,
            );
            let returned = crate::resource::initialized_summary_variant_merge::ReturnedPayload::collect(
                types, &function.params, &selected, &selected_aliases, self, value, variant,
            );
            facts.merge_path(variant, writes, ranges, returned);
        }
        true
    }
}

/// 戻り値と呼び出しの間に、引数の書き換えや任意の副作用が介在しないことを確認する。
fn returned_call<'a>(ops: &'a [ResourceOp], value: &'a Place) -> Option<&'a str> {
    let mut current = value;
    for op in ops.iter().rev() {
        match op {
            ResourceOp::Expr { .. } | ResourceOp::EndScope { .. } => {}
            ResourceOp::Read { source, output, .. } | ResourceOp::Move { source, output, .. }
                if output == current =>
            {
                current = source;
            }
            ResourceOp::DeclareLocal {
                place, mutable: false, initializer: Some(initializer), ..
            } if place == current => current = initializer,
            ResourceOp::Call {
                output, target: ResourceCallTarget::User { name, .. }, ..
            } if output == current => return Some(name.as_str()),
            _ => return None,
        }
    }
    None
}

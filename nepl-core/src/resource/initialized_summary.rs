extern crate alloc;
mod exclusive;
use alloc::string::String;
use alloc::vec::Vec;

use super::model::{
    Place, PlaceRoot, RawMemoryOp, ResourceFunction, ResourceMatchArm, ResourceMatchPattern,
    ResourceModule, ResourceOp, ResourceTerminator,
};
use super::initialized_variant::PendingVariantRawCellInitializations;
use super::variant_name::{returning_arm, variant_names_match, ReturnedVariants};
use crate::types::{TypeCtx, TypeId};
use alloc::collections::BTreeMap;

use super::initialized_summary_byte_range_model::{
    RawCellInitializationParamByteRange, RawCellInitializationReturnByteRange,
    RawCellInitializationVariantParamByteRange,
};
pub(super) use super::initialized_summary_release_model::{
    RawCellReleaseParamRequirement, RawCellReleaseRequirementKind,
};
use super::initialized_summary_variant_model::{
    RawCellInitializationVariantCondition, RawCellInitializationVariantParamCell,
    RawCellInitializationVariantParamRequirement,
};
use super::summary_index::{FunctionSummary, SummaryIndex};
use super::summary_projection::SummaryProjection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawCellInitializationFunctionSummary {
    pub(super) function: String,
    pub(super) type_params: Vec<TypeId>,
    pub(super) return_cells: Vec<RawCellInitializationReturnCell>,
    pub(super) return_byte_ranges: Vec<RawCellInitializationReturnByteRange>,
    pub(super) param_cells: Vec<RawCellInitializationParamCell>,
    pub(super) param_byte_ranges: Vec<RawCellInitializationParamByteRange>,
    pub(super) param_release_requirements: Vec<RawCellReleaseParamRequirement>,
    pub(super) variant_param_cells: Vec<RawCellInitializationVariantParamCell>,
    pub(super) variant_param_byte_ranges: Vec<RawCellInitializationVariantParamByteRange>,
    pub(super) variant_required_param_cells: Vec<RawCellInitializationVariantParamRequirement>,
    pub(super) variant_conditions: Vec<RawCellInitializationVariantCondition>,
}

#[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
std::thread_local! {
    pub(super) static RETURN_FLOW_BUILDS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// 不変の仮引数を直接照合し、選択した腕の値をそのまま返す関数。
/// 呼び出し先での移動検査には、実引数から判明した列挙子を適用しない。
struct ReturnedMatch<'a> {
    parameter: usize,
    input: TypeId,
    result: TypeId,
    arms: &'a [ResourceMatchArm],
}

impl<'a> ReturnedMatch<'a> {
    fn collect(function: &'a ResourceFunction, types: &TypeCtx) -> Option<Self> {
        if function.params.is_empty()
            || !super::initialized_summary_variant_type::return_type_may_have_variant_param_summary(
                types, function.result,
            )
        {
            return None;
        }
        let [block] = function.blocks.as_slice() else { return None };
        let ResourceTerminator::Return { value: Some(value), .. } = &block.terminator else {
            return None;
        };
        if !matches!(value.root, PlaceRoot::Temporary(_)) {
            return None;
        }
        let (prefix, input, arms) = block.ops.iter().enumerate().rev().find_map(|(i, op)| match op {
            ResourceOp::Match { output, scrutinee, scrutinee_is_borrow_target: false, arms, .. }
                if output == value => Some((&block.ops[..i], scrutinee, arms.as_slice())),
            _ => None,
        })?;
        let source = prefix.iter().rev().find_map(|op| match op {
            ResourceOp::Read { source, output, .. } | ResourceOp::Move { source, output, .. }
                if output == input => Some(source),
            _ => None,
        })?;
        let parameter = function.params.iter().position(|p| !p.mutable && p.place == *source)?;
        Some(Self { parameter, input: source.ty, result: function.result, arms })
    }

    fn selected(
        &self,
        types: &TypeCtx,
        args: &[Place],
        variants: &PendingVariantRawCellInitializations,
        result: TypeId,
    ) -> Option<&'a ResourceMatchArm> {
        let input = args.get(self.parameter)?;
        if !types.same_type(self.input, input.ty) || !types.same_type(self.result, result) {
            return None;
        }
        let tag = variants.range_variants()
            .find_map(|(known, tag)| (known == input).then_some(tag))?;
        // 一致した最初の腕が間接呼び出しを返すなら、後続のワイルドカードで
        // 代用できない。腕を選択した後にのみ、戻り値の構築式を調べる。
        self.arms.iter().find(|arm| match &arm.pattern {
            ResourceMatchPattern::Variant(name) => variant_names_match(name, tag),
            ResourceMatchPattern::Wildcard => true,
            _ => false,
        })
    }
}

/// 通常復帰できるバリアント、復帰経路を網羅する引数の集合、
/// 成功時の転送範囲を確認したメモリ操作を記録する。
/// 純粋な取り出し処理には、メモリを操作する関数の初期化要約が存在しない。
/// この索引は同一の関数本体と型表を使う一回の初期化検査の間だけ共有する。
pub(super) struct ReturnFlowFacts<'a> {
    constructors: ReturnedVariants<'a>,
    matches: BTreeMap<&'a str, ReturnedMatch<'a>>,
    variants: BTreeMap<&'a str, &'a ResourceMatchArm>,
    selected: BTreeMap<&'a str, Vec<usize>>,
    transfers: BTreeMap<&'a str, RawMemoryOp>,
    inputs: BTreeMap<&'a str, super::initialized_summary_read_guard::ReadInputs<'a>>,
}

impl<'a> ReturnFlowFacts<'a> {
    pub(super) fn new(module: &'a ResourceModule, types: &TypeCtx) -> Self {
        #[cfg(all(test, not(target_arch = "wasm32"), not(target_os = "none")))]
        RETURN_FLOW_BUILDS.with(|count| count.set(count.get() + 1));
        let mut variants = BTreeMap::new();
        let mut matches = BTreeMap::new();
        let mut selected = BTreeMap::new();
        let mut inputs = BTreeMap::new();
        for function in &module.functions {
            inputs.insert(function.name.as_str(), super::initialized_summary_read_guard::ReadInputs::new(function));
            if let Some(matched) = ReturnedMatch::collect(function, types) {
                matches.insert(function.name.as_str(), matched);
            }
            if let Some(arm) = returning_arm(function, types) {
                variants.insert(function.name.as_str(), arm);
            }
            if let Some(indices) =
                super::initialized_alias_flow_value_projection::selected_parameters(function, types)
            {
                selected.insert(function.name.as_str(), indices);
            }
        }
        let transfers = super::checked_transfer::collect(module, types);
        let constructors = ReturnedVariants::new(module, types);
        Self { constructors, matches, variants, selected, transfers, inputs }
    }
}

pub(super) struct RawCellInitializationFunctionSummaryIndex<'a> {
    entries: SummaryIndex<'a, RawCellInitializationFunctionSummary>,
    returning: Option<&'a ReturnFlowFacts<'a>>,
    pub(super) prefix_proofs: super::initialized_prefix_proof::ProofStack,
    pub(super) callback_reads: super::initialized_summary_read::CallbackReads,
}

impl<'a> RawCellInitializationFunctionSummaryIndex<'a> {
    #[cfg(test)]
    pub(super) fn new(entries: &'a [RawCellInitializationFunctionSummary]) -> Self {
        Self {
            entries: SummaryIndex::new(entries),
            returning: None,
            prefix_proofs: Default::default(),
            callback_reads: Default::default(),
        }
    }

    pub(super) fn with_flow_facts(
        entries: SummaryIndex<'a, RawCellInitializationFunctionSummary>,
        returning: &'a ReturnFlowFacts<'a>,
    ) -> Self {
        Self {
            entries,
            returning: Some(returning),
            prefix_proofs: Default::default(),
            callback_reads: Default::default(),
        }
    }

    pub(super) fn get(&self, name: &str) -> Option<&'a RawCellInitializationFunctionSummary> {
        self.entries.get(name)
    }

    pub(super) fn returning_arm(&self, name: &str) -> Option<&'a ResourceMatchArm> {
        self.returning?.variants.get(name).copied()
    }

    pub(super) fn returned_variant(
        &self,
        types: &TypeCtx,
        name: &str,
        ty: TypeId,
        args: &[Place],
        variants: &PendingVariantRawCellInitializations,
    ) -> Option<&'a str> {
        let flow = self.returning?;
        flow.constructors.get(types, name, ty).or_else(|| {
            let arm = flow.matches.get(name)?.selected(types, args, variants, ty)?;
            if !types.same_type(arm.value.ty, ty) {
                return None;
            }
            flow.constructors.tag(types, &arm.ops, &arm.value)
        })
    }

    pub(super) fn checked_transfer(&self, name: &str) -> Option<RawMemoryOp> {
        self.returning?.transfers.get(name).copied()
    }

    pub(super) fn selected_parameters(&self, name: &str) -> Option<&'a [usize]> {
        self.returning?.selected.get(name).map(Vec::as_slice)
    }

    pub(super) fn read_inputs(
        &self,
        name: &str,
    ) -> Option<&'a super::initialized_summary_read_guard::ReadInputs<'a>> {
        self.returning?.inputs.get(name)
    }
}

impl FunctionSummary for RawCellInitializationFunctionSummary {
    fn function_name(&self) -> &str {
        &self.function
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawCellInitializationReturnCell {
    pub(super) suffix: Vec<SummaryProjection>,
    pub(super) ty: TypeId,
    pub(super) holds_raw_address: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawCellInitializationParamCell {
    pub(super) param_index: usize,
    pub(super) suffix: Vec<SummaryProjection>,
    pub(super) ty: TypeId,
    pub(super) holds_raw_address: bool,
}

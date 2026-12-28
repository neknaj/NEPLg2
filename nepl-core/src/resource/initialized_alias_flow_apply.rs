extern crate alloc;

use crate::types::TypeCtx;
use alloc::vec::Vec;

use super::function_alias::FunctionAliasTable;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_flow::{same_fixed_projection_suffix, RawCellAddressReturnSummaryIndex};
use super::initialized_alias_flow_projection::substitute_summary_projection_offsets;
use super::model::{
    AggregateKind, Place, PlaceProjection, PlaceRoot, ResourceCallTarget, ResourceOffset,
};
use super::place_utils::{construct_aggregate_field_place, projected_place_with_concrete_type};

mod selected;
pub(super) use selected::selected_return_mappings;

pub(super) fn construct_raw_cell_address_alias_fields(
    raw_aliases: &mut RawCellAddressAliases,
    output: &Place,
    kind: &AggregateKind,
    inputs: &[Place],
) {
    for (index, input) in inputs.iter().enumerate() {
        let field = construct_aggregate_field_place(output, kind, index, input);
        // 集約値の各フィールドに、長さやバイト位置に関する整数の制約も引き継ぐ。
        raw_aliases.copy_value_aliases(input, &field);
    }
}

pub(super) fn apply_direct_call_raw_alias_summary(
    raw_aliases: &mut RawCellAddressAliases,
    output: &Place,
    target: &ResourceCallTarget,
    args: &[Place],
    summaries: &RawCellAddressReturnSummaryIndex<'_>,
    types: &TypeCtx,
) -> bool {
    let mappings =
        direct_return_mappings(Some(raw_aliases), output, target, args, summaries, types);
    apply_mappings(raw_aliases, &mappings)
}

pub(super) fn apply_indirect_call_raw_alias_summary(
    raw_aliases: &mut RawCellAddressAliases,
    function_aliases: &FunctionAliasTable,
    output: &Place,
    callee: &Place,
    args: &[Place],
    summaries: &RawCellAddressReturnSummaryIndex<'_>,
    types: &TypeCtx,
) -> bool {
    let mappings = indirect_return_mappings(
        Some(raw_aliases),
        function_aliases,
        output,
        callee,
        args,
        summaries,
        types,
    );
    apply_mappings(raw_aliases, &mappings)
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ReturnMapping {
    pub(super) source: Place,
    pub(super) target: Place,
    pub(super) conditional: bool,
}

pub(super) fn direct_return_mappings(
    raw_aliases: Option<&RawCellAddressAliases>,
    output: &Place,
    target: &ResourceCallTarget,
    args: &[Place],
    summaries: &RawCellAddressReturnSummaryIndex<'_>,
    types: &TypeCtx,
) -> Vec<ReturnMapping> {
    let ResourceCallTarget::User { name, .. } = target else {
        return Vec::new();
    };
    let Some(summary) = summaries.get(name) else {
        return Vec::new();
    };
    let mut mappings = Vec::with_capacity(summary.aliases.len());
    collect_mappings(raw_aliases, output, args, summary, types, &mut mappings);
    classify_mappings(mappings, false, types)
}

pub(super) fn indirect_return_mappings(
    raw_aliases: Option<&RawCellAddressAliases>,
    function_aliases: &FunctionAliasTable,
    output: &Place,
    callee: &Place,
    args: &[Place],
    summaries: &RawCellAddressReturnSummaryIndex<'_>,
    types: &TypeCtx,
) -> Vec<ReturnMapping> {
    let functions = function_aliases.function_symbols(callee);
    let mut mappings = Vec::new();
    for function in &functions {
        if let Some(summary) = summaries.get(function) {
            collect_mappings(raw_aliases, output, args, summary, types, &mut mappings);
        }
    }
    classify_mappings(mappings, functions.len() > 1, types)
}

/// すべての対応を呼び出し前の引数から求める。ある戻り値のフィールドを
/// 更新した結果が、別のフィールドの位置計算に影響することを防ぐ。
fn collect_mappings(
    raw_aliases: Option<&RawCellAddressAliases>,
    output: &Place,
    args: &[Place],
    summary: &super::initialized_alias_flow::RawCellAddressReturnSummary,
    types: &TypeCtx,
    mappings: &mut Vec<ReturnMapping>,
) {
    for (alias, arg) in summary
        .aliases
        .iter()
        .filter_map(|alias| args.get(alias.parameter_index).map(|arg| (alias, arg)))
    {
        let parameter_projection = substitute_summary_projection_offsets(
            raw_aliases,
            &alias.parameter_projection,
            summary,
            args,
        );
        let source = projected_place_with_concrete_type(
            types,
            arg,
            &parameter_projection,
            alias.parameter_ty,
        );
        let return_fallback_ty = if alias.return_ty == alias.parameter_ty {
            source.ty
        } else {
            alias.return_ty
        };
        let return_projection = substitute_summary_projection_offsets(
            raw_aliases,
            &alias.return_projection,
            summary,
            args,
        );
        let target = projected_place_with_concrete_type(
            types,
            output,
            &return_projection,
            return_fallback_ty,
        );
        mappings.push(ReturnMapping {
            source,
            target,
            conditional: alias.conditional,
        });
    }
}

/// 同じ領域に複数の引数が到達し得るときは、いずれの引数についても
/// 初期化の事実を戻り値に引き継がない。
fn classify_mappings(
    mut mappings: Vec<ReturnMapping>,
    multiple_callees: bool,
    types: &TypeCtx,
) -> Vec<ReturnMapping> {
    mappings.sort_unstable();
    // 型引数とアクセス先を確定すると、別々の要約が同じ対応を示す場合がある。
    // 全経路で成立する対応は、一部の経路での同じ対応も含む。
    mappings.dedup_by(|next, kept| {
        if next.source != kept.source || next.target != kept.target {
            return false;
        }
        kept.conditional &= next.conditional;
        true
    });
    for index in 0..mappings.len() {
        let mapping = &mappings[index];
        let target = &mapping.target.projections;
        let uncertain_offset = mapping
            .source
            .projections
            .iter()
            .chain(target)
            .any(|p| matches!(p, PlaceProjection::StorageOffset(ResourceOffset::Unknown)));
        let overlaps = mappings.iter().enumerate().any(|(other, candidate)| {
            other != index
                && (candidate.target.projections.starts_with(target)
                    || target.starts_with(&candidate.target.projections))
                && !same_projected_transfer(mapping, candidate, types)
        });
        mappings[index].conditional |= multiple_callees || uncertain_offset || overlaps;
    }
    mappings
}

/// 入出力の型と経路が一致するとき、値全体の対応とそのフィールドの
/// 対応は同じ転送を表す。未知のオフセットと異なる入力の対応は分ける。
fn same_projected_transfer(a: &ReturnMapping, b: &ReturnMapping, types: &TypeCtx) -> bool {
    let (parent, child) = if a.target.projections.len() < b.target.projections.len() {
        (a, b)
    } else {
        (b, a)
    };
    same_fixed_projection_suffix(
        child.source.suffix_after(&parent.source),
        child.target.suffix_after(&parent.target),
    ) && types.same_type(parent.source.ty, parent.target.ty)
        && types.same_type(child.source.ty, child.target.ty)
}

pub(super) fn apply_mappings(
    aliases: &mut RawCellAddressAliases,
    mappings: &[ReturnMapping],
) -> bool {
    let mut possible = Vec::new();
    for mapping in mappings {
        if mapping.conditional {
            possible.push((&mapping.source, &mapping.target));
        } else if let (PlaceRoot::I32Constant(value), []) =
            (&mapping.source.root, mapping.source.projections.as_slice())
        {
            // 集約値の移動では、移動元の各フィールドに属する事実を引き継ぐ。
            // 定数に別名を付けると代表が定数自身になり、移動元に値が残らない。
            aliases.clear(&mapping.target);
            aliases.set_i32_value(&mapping.target, *value);
        } else {
            aliases.copy_alias_if_tracked(&mapping.source, &mapping.target);
        }
    }
    if !possible.is_empty() {
        aliases.copy_possible_return_aliases(&possible);
    }
    !mappings.is_empty()
}

//! 所有領域の初期化範囲
//! 呼び出し時の証明を仮引数に写し、通常の検査器で戻り値の範囲を確認する。
//! 呼び出し側の仮定で得た範囲は、その呼び出しの結果だけに適用する。

use alloc::vec::Vec;

use super::cell_state::CellTable;
use super::cell_state_raw_range::{InitializedRawByteRange, InitializedRawRangeUnit};
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::drop_point_path::ResourceDropPointPath;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_flow_apply::ReturnMapping;
use super::initialized_path_state::ResourceCheckState;
use super::initialized_summary_build_relevance::reference_target_type;
use super::initialized_summary_byte_range_model::RawCellInitializationReturnByteRange;
use super::initialized_summary_engine::summary_check_engine;
use super::initialized_summary_return_byte_ranges::collect_return_initialized_raw_byte_ranges;
use super::initialized_summary_seed::seed_summary_input_place;
use super::model::{
    visit_ops, I32ValueCondition, Place, ResourceCallTarget, ResourceFunction, ResourceOp,
    ResourceTerminator,
};
use super::owner_summary_owner_token_type::type_contains_owner_token;
use super::place_utils::reference_target_place;

mod arguments;
mod callback;
mod count;
mod join;
mod returned;
mod stack;
#[cfg(test)]
mod tests;
pub(super) use arguments::{owned_raw_field, project_input_ranges, raw_address_field};
pub(super) use callback::scalar_callback;
pub(super) use count::ProvenRanges;
pub(super) use join::{preserve_returned_ranges, range_is_in_output};
pub(super) use returned::{apply_count_bounds, record_count_bounds, returned_count_field};
pub(super) use stack::ProofStack;

/// 借用する集約値が所有する初期化済み領域を別名の起点とする。
/// 領域を指定するフィールドだけを追跡し、長さや容量をアドレスと混同しない。
pub(super) fn mark_borrowed_storage(
    types: &crate::types::TypeCtx,
    cells: &CellTable,
    aliases: &mut RawCellAddressAliases,
    source: &Place,
) {
    for range in cells.initialized_raw_byte_ranges() {
        let address = range.address();
        if address.root == source.root
            && !aliases.contains_exact(address)
            && arguments::owned_raw_field(types, source, address)
            && aliases.canonicalize(address) == *address
        {
            aliases.ensure_marked(address);
        }
    }
}

pub(super) fn returned_ranges_for_call(
    engine: &ResourceCheckEngine<'_>,
    cells: &CellTable,
    aliases: &RawCellAddressAliases,
    output: &Place,
    target: &ResourceCallTarget,
    args: &[Place],
    mappings: &[ReturnMapping],
) -> ProvenRanges {
    if args.is_empty() || (cells.initialized_raw_byte_ranges().is_empty()
        && aliases.i32_facts.constant_candidates().next().is_none())
    {
        return ProvenRanges::default();
    }
    let ResourceCallTarget::User { name, scalar: None, .. } = target else {
        return ProvenRanges::default();
    };
    // 直接の移動と再確保には、既存の所有者の移送と容量の検査を適用する。
    if engine.types.is_copy(output.ty)
        || crate::resource_primitives::type_is_owner_token(engine.types, output.ty)
        || !type_contains_owner_token(engine.types, output.ty)
    {
        return ProvenRanges::default();
    }
    let Some(inputs) = engine.raw_init_summaries.read_inputs(name) else {
        return ProvenRanges::default();
    };
    let function = inputs.function();
    if !engine.types.same_type(function.result, output.ty) || !function.type_params.is_empty() {
        return ProvenRanges::default();
    }
    if !mappings.iter().any(|m| m.conditional)
        && !reassembles_storage(engine, name, output, args, mappings)
        && !rewraps_tagged_storage(engine.types, cells, output, args, mappings)
        && !updates_owner_in_loop(engine.types, function)
    {
        return ProvenRanges::default();
    }
    let returned = engine.i32_scalar_summaries.get(name)
        .map_or(&[][..], |summary| summary.facts.aliases.as_slice());
    let assumptions = project_input_ranges(engine.types, function, cells, aliases, args, returned);
    if assumptions.is_empty() {
        return ProvenRanges::default();
    }
    // 汎用の要約は整数をアドレスの候補として扱う。個別の呼び出しの
    // 再検査では、実引数の指す領域と別名が存在する位置だけを引き継ぐ。
    let mut address_params = Vec::new();
    for (index, arg) in args.iter().enumerate() {
        if address_argument(engine.types, cells, aliases, arg) {
            address_params.push(index);
        }
    }
    prove_returned_ranges(engine, function, &assumptions, &address_params)
}

fn address_argument(
    types: &crate::types::TypeCtx,
    cells: &CellTable,
    aliases: &RawCellAddressAliases,
    arg: &Place,
) -> bool {
    types.resolve_id(arg.ty) == types.i32() && aliases.has_storage_origin(types, cells, arg)
}

/// 各反復で所有者を入れ替える場合、引数から戻り値への固定した対応が
/// ないことがある。ここでは候補を選び、移動と使用量の対応は個別に検査する。
fn updates_owner_in_loop(types: &crate::types::TypeCtx, function: &ResourceFunction) -> bool {
    let [block] = function.blocks.as_slice() else { return false };
    let mut updates = false;
    visit_ops(&block.ops, &mut |op| {
        if let ResourceOp::Loop { body_ops, .. } = op {
            visit_ops(body_ops, &mut |step| {
                if let ResourceOp::Assign { target, .. } = step {
                    updates |= !types.is_copy(target.ty) && type_contains_owner_token(types, target.ty);
                }
            });
        }
    });
    updates
}

/// 列挙値から所有者を取り出して別の集約値に格納するとき、アドレスの対応が
/// 一意でも、元の列挙子と戻り値の列挙子が一致するとは限らない。呼び出し先で
/// 各経路のアドレスと長さを再度確認する。値全体の移動は通常の移送で扱う。
fn rewraps_tagged_storage(
    types: &crate::types::TypeCtx,
    cells: &CellTable,
    output: &Place,
    args: &[Place],
    mappings: &[ReturnMapping],
) -> bool {
    use super::model::{CellState, PlaceProjection};
    if mappings.iter().any(|m| m.target == *output) {
        return false;
    }
    cells.initialized_raw_byte_ranges().iter().any(|range| args.iter().any(|arg| {
        matches!(
            range.address.suffix_after(arg),
            Some([PlaceProjection::EnumPayload { .. }, ..])
        ) && matches!(cells.availability_state(arg), CellState::Moved)
            && range_is_in_output(types, arg, range)
    }))
}

/// 引数の所有領域を戻り値の一部へ移し、別の引数を長さとして格納するとき、
/// アドレスの要約だけでは両者の対応が定まらない。型付きの対応を候補の
/// 選別に使い、実際の範囲は構築式の検査で確定する。
fn reassembles_storage(
    engine: &ResourceCheckEngine<'_>,
    name: &str,
    output: &Place,
    args: &[Place],
    mappings: &[ReturnMapping],
) -> bool {
    let types = engine.types;
    if args.len() < 2 || !mappings.iter().any(|m| {
        m.target.suffix_after(output).is_some_and(|path| !path.is_empty())
            && !types.is_copy(m.source.ty)
            && types.same_type(m.source.ty, m.target.ty)
            && type_contains_owner_token(types, m.source.ty)
    }) {
        return false;
    }
    engine.i32_scalar_summaries.get(name).is_some_and(|summary| {
        summary.facts.aliases.iter().any(|alias| {
            !alias.return_projection.is_empty()
                && alias.parameter_projection.is_empty()
                && args.get(alias.parameter_index)
                    .is_some_and(|p| types.resolve_id(p.ty) == types.i32())
        })
    })
}

pub(super) fn prove_returned_ranges<'a>(
    engine: &ResourceCheckEngine<'a>,
    function: &'a ResourceFunction,
    assumptions: &[InitializedRawByteRange],
    address_params: &[usize],
) -> ProvenRanges {
    let [block] = function.blocks.as_slice() else { return ProvenRanges::default() };
    let ResourceTerminator::Return { value: Some(value), .. } = &block.terminator else {
        return ProvenRanges::default();
    };
    let mut supported = true;
    let mut has_loop = false;
    visit_ops(&block.ops, &mut |op| {
        has_loop |= matches!(op, ResourceOp::Loop { .. });
        if matches!(op, ResourceOp::IndirectCall { .. }) && !scalar_callback(engine.types, op) {
            supported = false;
        }
    });
    if !supported || (has_loop && !function.params.iter().any(|param| {
        assumptions.iter().any(|range| range_is_in_output(engine.types, &param.place, range))
    })) {
        return ProvenRanges::default();
    }
    let proofs = &engine.raw_init_summaries.prefix_proofs;
    proofs.evaluate(&function.name, assumptions, address_params, || {
        let mut proof = summary_check_engine(engine);
        proof.function = &function.name;
        proof.transform_range_certificates = None;
        let mut state = ResourceCheckState::new(
            CellTable::default(),
            CollectionSlotStateTable::new(),
            RawCellAddressAliases::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let types = proof.types;
        for (index, param) in function.params.iter().enumerate() {
            if types.resolve_id(param.place.ty) == types.i32() && !address_params.contains(&index) {
                state.cells.mark_initialized(&param.place);
            } else {
                seed_summary_input_place(types, &mut state.cells, &mut state.raw_aliases, &param.place);
            }
            if let Some(ty) = reference_target_type(types, param.place.ty) {
                let target = reference_target_place(&param.place, ty);
                seed_summary_input_place(types, &mut state.cells, &mut state.raw_aliases, &target);
            }
        }
        for range in assumptions {
            state.cells.add_initialized_raw_byte_range(
                &range.address, &range.count, range.unit, range.ty,
            );
            state.raw_aliases.add_i32_condition(&range.count, I32ValueCondition::NonNegative);
        }
        proof.check_ops(
            &mut state.cells,
            &mut state.collection_slots,
            &mut state.raw_aliases,
            &mut state.function_aliases,
            &mut state.pending_reallocs,
            &mut state.variant_initializations,
            &block.ops,
            ResourceDropPointPath { block: block.id, steps: Vec::new() },
        );
        if !proof.diagnostics.is_empty() {
            return ProvenRanges::default();
        }
        let mut ranges = Vec::new();
        collect_return_initialized_raw_byte_ranges(
            &mut ranges, types, &function.params, &state.cells, &state.raw_aliases, value,
        );
        ProvenRanges::from_return(ranges, types, &state, value)
    })
}

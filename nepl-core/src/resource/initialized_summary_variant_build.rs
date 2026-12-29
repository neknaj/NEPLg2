extern crate alloc;

use alloc::vec::Vec;

use crate::span::Span;

use super::cell_state::CellTable;
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::condition_fact::condition_fact_truth;
use super::drop_point_path::ResourceDropPointPath;
use super::function_alias::FunctionAliasTable;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_control_slot_transfer::transfer_control_value_slots as transfer_slots;
use super::initialized_summary_build_relevance::reference_target_type;
use super::initialized_summary_engine::summary_check_engine;
use super::initialized_summary_param_byte_ranges::collect_param_initialized_raw_byte_ranges;
use super::initialized_summary_param_cells::collect_param_initialized_raw_cells;
use super::initialized_summary_seed::seed_summary_input_place;
use super::initialized_summary_variant_condition::{
    collect_variant_param_value_conditions, push_unique_variant_path_condition,
};
use super::initialized_summary_variant_merge::VariantReturnFacts;
use super::initialized_summary_variant_model::RawCellInitializationVariantValueCondition;
use super::initialized_summary_variant_requirement::collect_variant_param_required_raw_cells;
use super::initialized_variant::PendingVariantRawCellInitializations;
use super::model::{
    AggregateKind, Place, RawMemoryOp, ResourceBlockId, ResourceConditionFact, ResourceLocal,
    ResourceMatchArm, ResourceOp,
};
use super::place_utils::{match_bind_payload_place, place_is_never, reference_target_place};
use super::raw_realloc::PendingRawReallocs;

#[cfg(test)]
mod tests;
mod byte_write_loop;

/// 分岐に先行する読み出しは、どちらの経路から復帰しても発生する。
/// 各区間の開始時の初期化状態を参照し、その後の書き込みと区別する。
struct VariantReadSegment<'a> {
    previous: Option<&'a VariantReadSegment<'a>>,
    input: &'a CellTable,
    aliases: &'a RawCellAddressAliases,
    ops: &'a [ResourceOp],
}

/// 列挙子ごとの検査でも、呼び出し元の初期化検査と同じ領域の移送を参照する。
pub(super) fn collect_variant_param_initialized_raw_cells_from_return(
    facts: &mut VariantReturnFacts,
    engine: &ResourceCheckEngine<'_>,
    params: &[ResourceLocal],
    ops: &[ResourceOp],
    returned: &Place,
    origin: (&[ResourceOp], &ResourceOp),
) {
    let types = engine.types;
    let mut cells = CellTable::default();
    let mut raw_aliases = RawCellAddressAliases::default();
    let function_aliases = FunctionAliasTable::default();
    let pending_reallocs = PendingRawReallocs::default();
    let variant_initializations = PendingVariantRawCellInitializations::default();
    for param in params {
        seed_summary_input_place(types, &mut cells, &mut raw_aliases, &param.place);
        if let Some(target_ty) = reference_target_type(types, param.place.ty) {
            let target = reference_target_place(&param.place, target_ty);
            seed_summary_input_place(types, &mut cells, &mut raw_aliases, &target);
        }
    }

    collect_variant_param_initialized_raw_cells_from_path(
        facts,
        engine,
        &cells,
        &raw_aliases,
        &function_aliases,
        &pending_reallocs,
        &variant_initializations,
        params,
        &mut Vec::new(),
        None,
        ops,
        returned,
        Some(origin),
    );
}

#[allow(clippy::too_many_arguments)]
fn collect_variant_param_initialized_raw_cells_from_nested_return(
    facts: &mut VariantReturnFacts,
    engine: &ResourceCheckEngine<'_>,
    cells: &CellTable,
    raw_aliases: &RawCellAddressAliases,
    function_aliases: &FunctionAliasTable,
    pending_reallocs: &PendingRawReallocs,
    variant_initializations: &PendingVariantRawCellInitializations,
    params: &[ResourceLocal],
    path_conditions: &mut Vec<RawCellInitializationVariantValueCondition>,
    read_prefix: Option<&VariantReadSegment<'_>>,
    before: &[ResourceOp],
    control: &ResourceOp,
) {
    let input = cells;
    let mut engine = summary_check_engine(engine);
    let mut cells = cells.clone();
    let mut collection_slots = CollectionSlotStateTable::new();
    let mut raw_aliases = raw_aliases.clone();
    let mut function_aliases = function_aliases.clone();
    let mut pending_reallocs = pending_reallocs.clone();
    let mut variant_initializations = variant_initializations.clone();

    let mut reads_memory = false;
    for op in before {
        reads_memory |= matches!(
            op,
            ResourceOp::RawMemory {
                operation: RawMemoryOp::Load | RawMemoryOp::LoadU8,
                ..
            }
        );
        engine.check_ops(
            &mut cells,
            &mut collection_slots,
            &mut raw_aliases,
            &mut function_aliases,
            &mut pending_reallocs,
            &mut variant_initializations,
            core::slice::from_ref(op),
            ResourceDropPointPath {
                block: ResourceBlockId(usize::MAX),
                steps: Vec::new(),
            },
        );
        engine.auto_drop_points.clear();
        engine.path_alternatives = Default::default();
    }

    let segment = reads_memory.then_some(VariantReadSegment {
        previous: read_prefix,
        input,
        aliases: &raw_aliases,
        ops: before,
    });
    let read_prefix = segment.as_ref().or(read_prefix);
    match control {
        ResourceOp::Branch {
            condition_fact,
            then_ops,
            then_value,
            else_ops,
            else_value,
            ..
        } => {
            collect_branch_variant_path(
                facts,
                &engine,
                &cells,
                &raw_aliases,
                &function_aliases,
                &pending_reallocs,
                &variant_initializations,
                params,
                path_conditions,
                read_prefix,
                before,
                condition_fact.as_ref(),
                true,
                then_ops,
                then_value,
            );
            collect_branch_variant_path(
                facts,
                &engine,
                &cells,
                &raw_aliases,
                &function_aliases,
                &pending_reallocs,
                &variant_initializations,
                params,
                path_conditions,
                read_prefix,
                before,
                condition_fact.as_ref(),
                false,
                else_ops,
                else_value,
            );
        }
        ResourceOp::Match {
            scrutinee,
            arms,
            span,
            ..
        } => {
            for arm in arms {
                collect_match_variant_path(
                    facts,
                    &engine,
                    &cells,
                    &raw_aliases,
                    &function_aliases,
                    &pending_reallocs,
                    &variant_initializations,
                    params,
                    path_conditions,
                    read_prefix,
                    scrutinee,
                    arm,
                    *span,
                );
            }
        }
        _ => facts.record_unknown_return(),
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_branch_variant_path(
    facts: &mut VariantReturnFacts,
    engine: &ResourceCheckEngine<'_>,
    cells: &CellTable,
    raw_aliases: &RawCellAddressAliases,
    function_aliases: &FunctionAliasTable,
    pending_reallocs: &PendingRawReallocs,
    variant_initializations: &PendingVariantRawCellInitializations,
    params: &[ResourceLocal],
    path_conditions: &mut Vec<RawCellInitializationVariantValueCondition>,
    read_prefix: Option<&VariantReadSegment<'_>>,
    before: &[ResourceOp],
    condition_fact: Option<&ResourceConditionFact>,
    truthy_path: bool,
    path_ops: &[ResourceOp],
    path_value: &Place,
) {
    if place_is_never(engine.types, path_value)
        || condition_fact
            .and_then(|fact| condition_fact_truth(raw_aliases, fact))
            .is_some_and(|value| value != truthy_path)
    {
        return;
    }
    let mut path_cells = cells.clone();
    let mut path_aliases = raw_aliases.clone();
    let mut path_pending_reallocs = pending_reallocs.clone();
    // 分岐時点の別名だけで仮引数に関する条件を確定する。子の経路では
    // 新たな条件だけを末尾に追加し、兄弟の経路に移る前に元の長さに戻す。
    let inherited = path_conditions.len();
    collect_variant_param_value_conditions(
        path_conditions, condition_fact, truthy_path, raw_aliases, params,
    );
    let path_engine = summary_check_engine(engine);
    path_engine.apply_branch_condition_fact(
        &mut path_cells,
        &mut path_aliases,
        &mut path_pending_reallocs,
        condition_fact,
        truthy_path,
    );
    if let Some(range) = byte_write_loop::completed(
        engine, params, before, condition_fact, truthy_path,
    ) {
        path_cells.add_initialized_raw_byte_range(
            &range.address, &range.count, range.unit, range.ty,
        );
    }
    collect_variant_param_initialized_raw_cells_from_path(
        facts,
        &path_engine,
        &path_cells,
        &path_aliases,
        function_aliases,
        &path_pending_reallocs,
        variant_initializations,
        params,
        path_conditions,
        read_prefix,
        path_ops,
        path_value,
        variant_return_origin(path_ops, path_value),
    );
    path_conditions.truncate(inherited);
}

#[allow(clippy::too_many_arguments)]
fn collect_match_variant_path(
    facts: &mut VariantReturnFacts,
    engine: &ResourceCheckEngine<'_>,
    cells: &CellTable,
    raw_aliases: &RawCellAddressAliases,
    function_aliases: &FunctionAliasTable,
    pending_reallocs: &PendingRawReallocs,
    variant_initializations: &PendingVariantRawCellInitializations,
    params: &[ResourceLocal],
    path_conditions: &mut Vec<RawCellInitializationVariantValueCondition>,
    read_prefix: Option<&VariantReadSegment<'_>>,
    scrutinee: &Place,
    arm: &ResourceMatchArm,
    span: Span,
) {
    if place_is_never(engine.types, &arm.value) {
        return;
    }
    let mut path_engine = summary_check_engine(engine);
    let mut path_cells = cells.clone();
    let mut path_collection_slots = CollectionSlotStateTable::new();
    let mut path_aliases = raw_aliases.clone();
    let mut path_function_aliases = function_aliases.clone();
    let mut path_pending_reallocs = pending_reallocs.clone();
    let mut path_variant_initializations = variant_initializations.clone();
    if !apply_match_arm_entry(
        &mut path_engine,
        &mut path_cells,
        &mut path_collection_slots,
        &mut path_aliases,
        &mut path_function_aliases,
        &mut path_pending_reallocs,
        &mut path_variant_initializations,
        scrutinee,
        arm,
        span,
    ) {
        return;
    }
    // 返却された列挙子を検査して得た長さの下限を、その枝に限って
    // 引き継ぐ。値の変化しない整数の仮引数に直接成立する条件だけを使う。
    let inherited = path_conditions.len();
    for (index, param) in params.iter().enumerate() {
        if !param.mutable && engine.types.resolve_id(param.place.ty) == engine.types.i32()
            && path_aliases.i32_condition_is_known_true(
                &param.place, super::model::I32ValueCondition::NonNegative,
            )
            && !raw_aliases.i32_condition_is_known_true(
                &param.place, super::model::I32ValueCondition::NonNegative,
            )
        {
            let bound = RawCellInitializationVariantValueCondition {
                param_index: index,
                suffix: Vec::new(),
                ty: param.place.ty,
                condition: super::initialized_summary_condition::RawCellValueCondition::NonNegative,
            };
            if !path_conditions.contains(&bound) {
                path_conditions.push(bound);
            }
        }
    }
    collect_variant_param_initialized_raw_cells_from_path(
        facts,
        &path_engine,
        &path_cells,
        &path_aliases,
        &path_function_aliases,
        &path_pending_reallocs,
        &path_variant_initializations,
        params,
        path_conditions,
        read_prefix,
        &arm.ops,
        &arm.value,
        variant_return_origin(&arm.ops, &arm.value),
    );
    path_conditions.truncate(inherited);
}

#[allow(clippy::too_many_arguments)]
fn collect_variant_param_initialized_raw_cells_from_path(
    facts: &mut VariantReturnFacts,
    engine: &ResourceCheckEngine<'_>,
    cells: &CellTable,
    raw_aliases: &RawCellAddressAliases,
    function_aliases: &FunctionAliasTable,
    pending_reallocs: &PendingRawReallocs,
    variant_initializations: &PendingVariantRawCellInitializations,
    params: &[ResourceLocal],
    path_conditions: &mut Vec<RawCellInitializationVariantValueCondition>,
    read_prefix: Option<&VariantReadSegment<'_>>,
    path_ops: &[ResourceOp],
    returned: &Place,
    origin: Option<(&[ResourceOp], &ResourceOp)>,
) {
    let variant = match origin {
        Some((
            _,
            ResourceOp::Construct {
                kind: AggregateKind::Enum { variant, .. },
                ..
            },
        )) => variant.as_str(),
        Some((before, control)) => {
            collect_variant_param_initialized_raw_cells_from_nested_return(
                facts,
                engine,
                cells,
                raw_aliases,
                function_aliases,
                pending_reallocs,
                variant_initializations,
                params,
                path_conditions,
                read_prefix,
                before,
                control,
            );
            return;
        }
        None => {
            facts.record_unknown_return();
            return;
        }
    };
    let mut path_engine = summary_check_engine(engine);
    let mut path_cells = cells.clone();
    let mut path_collection_slots = CollectionSlotStateTable::new();
    let mut path_aliases = raw_aliases.clone();
    let mut path_function_aliases = function_aliases.clone();
    let mut path_pending_reallocs = pending_reallocs.clone();
    let mut path_variant_initializations = variant_initializations.clone();
    path_engine.check_ops(
        &mut path_cells,
        &mut path_collection_slots,
        &mut path_aliases,
        &mut path_function_aliases,
        &mut path_pending_reallocs,
        &mut path_variant_initializations,
        path_ops,
        ResourceDropPointPath {
            block: ResourceBlockId(usize::MAX),
            steps: Vec::new(),
        },
    );
    path_engine.auto_drop_points.clear();
    path_engine.path_alternatives = Default::default();

    push_unique_variant_path_condition(&mut facts.conditions, variant, path_conditions.clone());

    let mut path_param_cells = Vec::new();
    collect_param_initialized_raw_cells(
        &mut path_param_cells,
        path_engine.types,
        &path_cells,
        &path_aliases,
        params,
    );
    let mut path_param_byte_ranges = Vec::new();
    collect_param_initialized_raw_byte_ranges(
        &mut path_param_byte_ranges,
        path_engine.types,
        &path_cells,
        &path_aliases,
        params,
    );
    let payload = super::initialized_summary_variant_merge::ReturnedPayload::collect(
        path_engine.types, params, &path_cells, &path_aliases,
        &path_variant_initializations, returned, variant,
    );
    if let Some((_, constructor)) = origin {
        facts.record_payload_count(
            &path_engine, &path_cells, &path_aliases, params, constructor,
        );
    }
    facts.merge_path(variant, path_param_cells, path_param_byte_ranges, payload);
    let last = VariantReadSegment {
        previous: read_prefix,
        input: cells,
        aliases: &path_aliases,
        ops: path_ops,
    };
    let mut current = Some(&last);
    while let Some(segment) = current {
        collect_variant_param_required_raw_cells(
            &mut facts.requirements,
            path_engine.types,
            path_engine.raw_init_summaries,
            segment.input,
            variant,
            segment.ops,
            segment.aliases,
            params,
        );
        current = segment.previous;
    }
}

/// 戻り値を生成した構築または分岐と、それに先行する命令列を取得する。
/// 不変束縛の読み出しと移動は値を保存する。可変束縛の初期値は根拠にしない。
pub(super) fn variant_return_origin<'a>(
    ops: &'a [ResourceOp],
    value: &Place,
) -> Option<(&'a [ResourceOp], &'a ResourceOp)> {
    let mut current = value;
    for (index, op) in ops.iter().enumerate().rev() {
        match op {
            ResourceOp::Construct {
                output,
                kind: AggregateKind::Enum { .. },
                ..
            }
            | ResourceOp::Branch { output, .. }
            | ResourceOp::Match { output, .. }
                if output == current =>
            {
                return Some((&ops[..index], op));
            }
            ResourceOp::Read { source, output, .. } | ResourceOp::Move { source, output, .. }
                if output == current =>
            {
                current = source;
            }
            ResourceOp::DeclareLocal {
                place,
                mutable: false,
                initializer: Some(initializer),
                ..
            } if place == current => {
                current = initializer;
            }
            _ => {}
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn apply_match_arm_entry(
    path_engine: &mut ResourceCheckEngine<'_>,
    path_cells: &mut CellTable,
    path_collection_slots: &mut CollectionSlotStateTable,
    path_raw_aliases: &mut RawCellAddressAliases,
    path_function_aliases: &mut FunctionAliasTable,
    path_pending_reallocs: &mut PendingRawReallocs,
    path_variant_initializations: &mut PendingVariantRawCellInitializations,
    scrutinee: &Place,
    arm: &ResourceMatchArm,
    span: Span,
) -> bool {
    if !path_variant_initializations.match_arm_reachable(scrutinee, &arm.pattern) {
        return false;
    }
    if let Some(bind_local) = &arm.bind_local {
        path_cells.mark_initialized(bind_local);
        if let Some(source) = match_bind_payload_place(scrutinee, arm, bind_local) {
            path_engine.copy_raw_alias_and_rekey_cells(
                path_cells,
                path_raw_aliases,
                &source,
                bind_local,
            );
            path_raw_aliases.copy_scalar_facts_if_tracked(&source, bind_local);
            path_cells.transfer_raw_cell_loaded_value_origin(&source, bind_local);
            transfer_slots(
                path_engine,
                path_collection_slots,
                &source,
                bind_local,
                span,
            );
            path_function_aliases.copy_alias(&source, bind_local);
            path_pending_reallocs.copy_result(&source, bind_local);
            path_variant_initializations.copy_result(&source, bind_local);
        } else {
            path_raw_aliases.clear(bind_local);
            path_pending_reallocs.clear_result(bind_local);
            path_variant_initializations.clear_result(bind_local);
        }
    }
    path_variant_initializations.apply_bound_arm(
        path_engine.types,
        path_cells,
        path_raw_aliases,
        scrutinee,
        arm,
    );
    true
}

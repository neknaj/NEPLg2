use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId, TypeKind};

use super::function_alias::{construct_function_alias_fields, FunctionAliasTable};
use super::initialized_alias_flow::{
    expr_kind_preserves_raw_alias, expr_output_preserves_raw_alias, push_unique_return_alias,
    RawCellAddressReturnAlias, RawCellAddressReturnSummaryIndex,
};
use super::initialized_alias_flow_apply::{
    direct_return_mappings, indirect_return_mappings, ReturnMapping,
};
use super::model::{
    EffectOp, Place, PlaceProjection, ResourceCallTarget, ResourceFunction, ResourceOp,
    ResourceTerminator,
};
use super::place_utils::{
    construct_aggregate_field_place, match_bind_payload_place, place_is_never,
    place_suffix_after_prefix, replace_place_prefix,
};

/// 射影の要約では個々の引数との対応を保つ。選択の検査では同じ場所に到達する
/// 引数の集合を経路ごとに求め、全経路で対応を証明できた場合に限り統合する。
#[derive(Debug, Clone, PartialEq, Eq)]
enum ParameterSource {
    Exact(usize),
    Selection(Vec<usize>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ValueProjectionAlias {
    conditional: bool,
    place: Place,
    source: ParameterSource,
    parameter_projection: Vec<PlaceProjection>,
    parameter_ty: TypeId,
}

pub(super) fn function_value_projection_return_aliases(
    function: &ResourceFunction,
    summaries: &RawCellAddressReturnSummaryIndex<'_>,
    types: &TypeCtx,
) -> Vec<RawCellAddressReturnAlias> {
    if !function_allows_value_projection_summary(function) {
        return Vec::new();
    }
    let mut value_aliases = function
        .params
        .iter()
        .enumerate()
        .filter(|(_, param)| type_can_seed_value_projection_summary(types, param.place.ty))
        .map(|(index, param)| ValueProjectionAlias {
            place: param.place.clone(),
            conditional: false,
            source: ParameterSource::Exact(index),
            parameter_projection: Vec::new(),
            parameter_ty: param.place.ty,
        })
        .collect::<Vec<_>>();
    let mut function_aliases = FunctionAliasTable::default();
    for block in &function.blocks {
        propagate_value_projection_ops(
            &mut value_aliases,
            &mut function_aliases,
            &block.ops,
            summaries,
            types,
        );
        if let ResourceTerminator::Return {
            value: Some(value), ..
        } = &block.terminator
        {
            return value_projection_return_aliases(&value_aliases, value);
        }
    }
    Vec::new()
}

/// 同型の引数から値を選ぶ分岐について、通常復帰する全経路を調べる。
/// 戻り値に到達した引数だけを宣言順で返す。
/// 戻り値の候補に新しい構築結果や由来不明の呼び出し結果を含む場合、対応は成立しない。
pub(super) fn selected_parameters(
    function: &ResourceFunction,
    types: &TypeCtx,
) -> Option<Vec<usize>> {
    let [block] = function.blocks.as_slice() else {
        return None;
    };
    let ResourceTerminator::Return {
        value: Some(value), ..
    } = &block.terminator
    else {
        return None;
    };
    if function.params.len() < 2
        || !block
            .ops
            .iter()
            .any(|op| matches!(op, ResourceOp::Branch { .. } | ResourceOp::Match { .. }))
        || !type_can_seed_value_projection_summary(types, function.result)
        || matches!(
            types.get_ref(types.resolve_id(function.result)),
            TypeKind::Reference(_, _)
        )
    {
        return None;
    }
    let parameters: Vec<_> = function
        .params
        .iter()
        .enumerate()
        .filter_map(|(i, p)| types.same_type(p.place.ty, function.result).then_some(i))
        .collect();
    if parameters.len() < 2 || !block.ops.iter().all(selection_preserves_inputs) {
        return None;
    }
    if !crate::resource_primitives::type_is_raw_pointer(types, function.result)
        && (types.is_copy(function.result)
            || !super::owner_summary_owner_token_type::type_contains_owner_token(
                types,
                function.result,
            )
            || super::collection_slot_owner_carrier::type_carries_collection_slot_owner(
                types,
                function.result,
            ))
    {
        return None;
    }
    let mut aliases: Vec<_> = parameters
        .iter()
        .map(|&i| ValueProjectionAlias {
            place: function.params[i].place.clone(),
            parameter_ty: function.result,
            source: ParameterSource::Selection(alloc::vec![i]),
            parameter_projection: Vec::new(),
            conditional: false,
        })
        .collect();
    propagate_value_projection_ops(
        &mut aliases,
        &mut FunctionAliasTable::default(),
        &block.ops,
        &RawCellAddressReturnSummaryIndex::new(&[]),
        types,
    );
    let returned = aliases
        .into_iter()
        .find(|a| a.place == *value && !a.conditional && a.parameter_projection.is_empty())?;
    let ParameterSource::Selection(mut indices) = returned.source else {
        return None;
    };
    indices.sort_unstable();
    Some(indices)
}

fn selection_preserves_inputs(op: &ResourceOp) -> bool {
    match op {
        ResourceOp::Branch {
            then_ops, else_ops, ..
        } => then_ops
            .iter()
            .chain(else_ops)
            .all(selection_preserves_inputs),
        ResourceOp::Match { arms, .. } => arms
            .iter()
            .all(|a| a.ops.iter().all(selection_preserves_inputs)),
        ResourceOp::Assign { target, .. } => target.projections.is_empty(),
        _ => value_projection_op_is_simple(op),
    }
}

fn function_allows_value_projection_summary(function: &ResourceFunction) -> bool {
    function_has_simple_value_projection_body(function)
}

pub(super) fn type_can_seed_value_projection_summary(types: &TypeCtx, ty: TypeId) -> bool {
    match types.get_ref(types.resolve_id(ty)) {
        TypeKind::Struct { .. }
        | TypeKind::Enum { .. }
        | TypeKind::Tuple { .. }
        | TypeKind::Apply { .. }
        | TypeKind::Reference(_, _)
        | TypeKind::Box(_) => true,
        TypeKind::Named(_) => {
            let resolved = types.resolve_named_type_id(ty);
            resolved != ty && type_can_seed_value_projection_summary(types, resolved)
        }
        TypeKind::Unit
        | TypeKind::I32
        | TypeKind::U8
        | TypeKind::F32
        | TypeKind::Bool
        | TypeKind::Char
        | TypeKind::Str
        | TypeKind::Never
        | TypeKind::Function { .. }
        | TypeKind::Var(_) => false,
    }
}

fn function_has_simple_value_projection_body(function: &ResourceFunction) -> bool {
    let [block] = function.blocks.as_slice() else {
        return false;
    };
    block.ops.iter().all(value_projection_op_is_simple)
}

fn value_projection_op_is_simple(op: &ResourceOp) -> bool {
    matches!(
        op,
        ResourceOp::DeclareLocal { .. }
            | ResourceOp::Read { .. }
            | ResourceOp::Move { .. }
            | ResourceOp::Assign { .. }
            | ResourceOp::Construct { .. }
            | ResourceOp::FunctionValue { .. }
            | ResourceOp::Call { .. }
            | ResourceOp::IndirectCall { .. }
            | ResourceOp::Expr { .. }
            | ResourceOp::CallEffect { .. }
            | ResourceOp::EndScope { .. }
    )
}

fn propagate_value_projection_ops(
    value_aliases: &mut Vec<ValueProjectionAlias>,
    function_aliases: &mut FunctionAliasTable,
    ops: &[ResourceOp],
    summaries: &RawCellAddressReturnSummaryIndex<'_>,
    types: &TypeCtx,
) {
    for op in ops {
        propagate_value_projection_op(value_aliases, function_aliases, op, summaries, types);
    }
}

fn propagate_value_projection_op(
    value_aliases: &mut Vec<ValueProjectionAlias>,
    function_aliases: &mut FunctionAliasTable,
    op: &ResourceOp,
    summaries: &RawCellAddressReturnSummaryIndex<'_>,
    types: &TypeCtx,
) {
    match op {
        ResourceOp::DeclareLocal {
            place, initializer, ..
        } => {
            if let Some(initializer) = initializer {
                copy_value_projection_aliases(value_aliases, initializer, place);
                function_aliases.copy_alias(initializer, place);
            } else {
                clear_value_projection_aliases(value_aliases, place);
            }
        }
        ResourceOp::Read { source, output, .. } | ResourceOp::Move { source, output, .. } => {
            copy_value_projection_aliases(value_aliases, source, output);
            function_aliases.copy_alias(source, output);
        }
        ResourceOp::Assign { target, value, .. } => {
            copy_value_projection_aliases(value_aliases, value, target);
            function_aliases.copy_alias(value, target);
        }
        ResourceOp::Construct {
            output,
            kind,
            inputs,
            ..
        } => {
            clear_value_projection_aliases(value_aliases, output);
            for (index, input) in inputs.iter().enumerate() {
                let field = construct_aggregate_field_place(output, kind, index, input);
                copy_value_projection_aliases(value_aliases, input, &field);
            }
            construct_function_alias_fields(function_aliases, output, kind, inputs);
        }
        ResourceOp::FunctionValue {
            output,
            identity,
            value_kind,
            ..
        } => {
            clear_value_projection_aliases(value_aliases, output);
            function_aliases.set_alias(output, identity.clone(), *value_kind);
        }
        ResourceOp::Call {
            output,
            target,
            args,
            effect,
            ..
        } => {
            if matches!(
                effect,
                EffectOp::InternalAlloc { .. } | EffectOp::UnsafeMemory { .. }
            ) || !apply_direct_call_value_projection_summary(
                value_aliases,
                output,
                target,
                args,
                summaries,
                types,
            ) {
                clear_value_projection_aliases(value_aliases, output);
            }
        }
        ResourceOp::IndirectCall {
            output,
            callee,
            args,
            ..
        } => {
            if !apply_indirect_call_value_projection_summary(
                value_aliases,
                function_aliases,
                output,
                callee,
                args,
                summaries,
                types,
            ) {
                clear_value_projection_aliases(value_aliases, output);
            }
        }
        ResourceOp::Branch {
            output,
            then_ops,
            then_value,
            else_ops,
            else_value,
            ..
        } => {
            let mut alias_paths = Vec::new();
            let mut function_paths = Vec::new();
            for (ops, value) in [(then_ops, then_value), (else_ops, else_value)] {
                if place_is_never(types, value) {
                    continue;
                }
                let mut aliases = value_aliases.clone();
                let mut functions = function_aliases.clone();
                propagate_value_projection_ops(&mut aliases, &mut functions, ops, summaries, types);
                copy_value_projection_aliases(&mut aliases, value, output);
                functions.copy_alias(value, output);
                alias_paths.push(aliases);
                function_paths.push(functions);
            }
            if !alias_paths.is_empty() {
                *value_aliases = merge_value_projection_alias_paths(&alias_paths);
                *function_aliases = FunctionAliasTable::merge_paths(&function_paths);
            }
        }
        ResourceOp::Loop {
            condition_ops,
            body_ops,
            ..
        } => {
            let mut condition_aliases = value_aliases.clone();
            let mut condition_function_aliases = function_aliases.clone();
            propagate_value_projection_ops(
                &mut condition_aliases,
                &mut condition_function_aliases,
                condition_ops,
                summaries,
                types,
            );
            let mut body_aliases = condition_aliases.clone();
            let mut body_function_aliases = condition_function_aliases.clone();
            propagate_value_projection_ops(
                &mut body_aliases,
                &mut body_function_aliases,
                body_ops,
                summaries,
                types,
            );
            *value_aliases = merge_value_projection_alias_paths(&[condition_aliases, body_aliases]);
            *function_aliases = FunctionAliasTable::merge_paths(&[
                condition_function_aliases,
                body_function_aliases,
            ]);
        }
        ResourceOp::Match {
            output,
            scrutinee,
            arms,
            ..
        } => {
            let mut alias_paths = Vec::new();
            let mut function_alias_paths = Vec::new();
            for arm in arms {
                if place_is_never(types, &arm.value) {
                    continue;
                }
                let mut arm_aliases = value_aliases.clone();
                let mut arm_function_aliases = function_aliases.clone();
                if let Some(bind_local) = &arm.bind_local {
                    if let Some(source) = match_bind_payload_place(scrutinee, arm, bind_local) {
                        copy_value_projection_aliases(&mut arm_aliases, &source, bind_local);
                        arm_function_aliases.copy_alias(&source, bind_local);
                    } else {
                        clear_value_projection_aliases(&mut arm_aliases, bind_local);
                    }
                }
                propagate_value_projection_ops(
                    &mut arm_aliases,
                    &mut arm_function_aliases,
                    &arm.ops,
                    summaries,
                    types,
                );
                copy_value_projection_aliases(&mut arm_aliases, &arm.value, output);
                arm_function_aliases.copy_alias(&arm.value, output);
                alias_paths.push(arm_aliases);
                function_alias_paths.push(arm_function_aliases);
            }
            if !alias_paths.is_empty() {
                *value_aliases = merge_value_projection_alias_paths(&alias_paths);
                *function_aliases = FunctionAliasTable::merge_paths(&function_alias_paths);
            }
        }
        ResourceOp::Expr { output, kind, .. } => {
            if !expr_kind_preserves_raw_alias(*kind)
                && !expr_output_preserves_raw_alias(types, *kind, output)
            {
                clear_value_projection_aliases(value_aliases, output);
            }
        }
        ResourceOp::RawMemory { output, .. }
        | ResourceOp::RawAddressAlias { target: output, .. }
        | ResourceOp::RawAddressView { target: output, .. }
        | ResourceOp::Borrow { output, .. } => {
            clear_value_projection_aliases(value_aliases, output)
        }
        ResourceOp::StorageOrigin { .. } => {}
        ResourceOp::Drop { place, .. } => clear_value_projection_aliases(value_aliases, place),
        ResourceOp::CallEffect { .. }
        | ResourceOp::EndScope { .. }
        | ResourceOp::CollectionSlotLifecycle { .. }
        | ResourceOp::CollectionStorageRelocate { .. }
        | ResourceOp::CollectionSlotDropTraversal { .. }
        | ResourceOp::CollectionSlotTransformRange { .. } => {}
    }
}

fn copy_value_projection_aliases(
    aliases: &mut Vec<ValueProjectionAlias>,
    source: &Place,
    target: &Place,
) {
    if source == target {
        return;
    }
    let copies = aliases
        .iter()
        .filter_map(|alias| {
            replace_place_prefix(&alias.place, source, target).map(|place| ValueProjectionAlias {
                place,
                ..alias.clone()
            })
        })
        .collect::<Vec<_>>();
    clear_value_projection_aliases(aliases, target);
    for copy in copies {
        push_unique_value_projection_alias(aliases, copy);
    }
}

fn clear_value_projection_aliases(aliases: &mut Vec<ValueProjectionAlias>, place: &Place) {
    aliases.retain(|alias| place_suffix_after_prefix(&alias.place, place).is_none());
}

fn merge_value_projection_alias_paths(
    paths: &[Vec<ValueProjectionAlias>],
) -> Vec<ValueProjectionAlias> {
    let Some((first, rest)) = paths.split_first() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    'candidate: for alias in first {
        let mut merged = alias.clone();
        for path in rest {
            let Some(other) = path.iter().find(|item| {
                item.place == alias.place
                    && item.parameter_projection == alias.parameter_projection
                    && item.parameter_ty == alias.parameter_ty
                    && item.conditional == alias.conditional
                    && (item.source == alias.source
                        || matches!(
                            (&item.source, &alias.source),
                            (ParameterSource::Selection(_), ParameterSource::Selection(_))
                        ))
            }) else {
                continue 'candidate;
            };
            if let (ParameterSource::Selection(indices), ParameterSource::Selection(alternatives)) =
                (&mut merged.source, &other.source)
            {
                for &index in alternatives {
                    if !indices.contains(&index) {
                        indices.push(index);
                    }
                }
            }
        }
        push_unique_value_projection_alias(&mut out, merged);
    }
    out
}

fn value_projection_return_aliases(
    aliases: &[ValueProjectionAlias],
    value: &Place,
) -> Vec<RawCellAddressReturnAlias> {
    let mut out = Vec::new();
    for alias in aliases {
        let Some(return_projection) = place_suffix_after_prefix(&alias.place, value) else {
            continue;
        };
        let ParameterSource::Exact(parameter_index) = alias.source else {
            continue;
        };
        push_unique_return_alias(
            &mut out,
            RawCellAddressReturnAlias {
                parameter_index,
                conditional: alias.conditional,
                parameter_projection: alias.parameter_projection.clone(),
                parameter_ty: alias.parameter_ty,
                return_projection,
                return_ty: alias.place.ty,
            },
        );
    }
    out
}

fn push_unique_value_projection_alias(
    aliases: &mut Vec<ValueProjectionAlias>,
    alias: ValueProjectionAlias,
) {
    if !aliases.iter().any(|existing| existing == &alias) {
        aliases.push(alias);
    }
}

fn apply_direct_call_value_projection_summary(
    value_aliases: &mut Vec<ValueProjectionAlias>,
    output: &Place,
    target: &ResourceCallTarget,
    args: &[Place],
    summaries: &RawCellAddressReturnSummaryIndex<'_>,
    types: &TypeCtx,
) -> bool {
    let mappings = direct_return_mappings(None, output, target, args, summaries, types);
    apply_value_projection_mappings(value_aliases, output, mappings)
}

fn apply_indirect_call_value_projection_summary(
    value_aliases: &mut Vec<ValueProjectionAlias>,
    function_aliases: &FunctionAliasTable,
    output: &Place,
    callee: &Place,
    args: &[Place],
    summaries: &RawCellAddressReturnSummaryIndex<'_>,
    types: &TypeCtx,
) -> bool {
    let mappings = indirect_return_mappings(
        None,
        function_aliases,
        output,
        callee,
        args,
        summaries,
        types,
    );
    apply_value_projection_mappings(value_aliases, output, mappings)
}

fn apply_value_projection_mappings(
    aliases: &mut Vec<ValueProjectionAlias>,
    output: &Place,
    mappings: Vec<ReturnMapping>,
) -> bool {
    if mappings.is_empty() {
        return false;
    }
    let mut copies = Vec::new();
    for mapping in mappings {
        for alias in aliases.iter() {
            if let Some(place) =
                replace_place_prefix(&alias.place, &mapping.source, &mapping.target)
            {
                push_unique_value_projection_alias(
                    &mut copies,
                    ValueProjectionAlias {
                        place,
                        conditional: alias.conditional || mapping.conditional,
                        ..alias.clone()
                    },
                );
            }
        }
    }
    clear_value_projection_aliases(aliases, output);
    aliases.extend(copies);
    true
}

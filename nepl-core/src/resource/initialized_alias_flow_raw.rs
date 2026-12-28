use alloc::vec::Vec;

use crate::types::TypeCtx;

use super::function_alias::{construct_function_alias_fields, FunctionAliasTable};
use super::initialized_alias::{ProjectedRawCellAddressAlias, RawCellAddressAliases};
use super::initialized_alias_flow::{
    expr_kind_preserves_raw_alias, expr_output_preserves_raw_alias, push_unique_return_alias,
    RawCellAddressReturnAlias, RawCellAddressReturnSummaryIndex,
};
use super::initialized_alias_flow_apply::{
    apply_direct_call_raw_alias_summary, apply_indirect_call_raw_alias_summary,
    construct_raw_cell_address_alias_fields,
};
use super::model::{
    EffectOp, Place, RawMemoryOp, ResourceFunction, ResourceOp, ResourceTerminator,
};
use super::place_utils::{match_bind_payload_place, place_is_never, reference_target_place};
use super::summary_projection::canonicalize_return_offsets;
use super::variant_name::ReturnedVariants;

pub(super) fn function_raw_cell_address_return_aliases(
    function: &ResourceFunction,
    seed: Option<&Place>,
    parameters: &[usize],
    summaries: &RawCellAddressReturnSummaryIndex<'_>,
    constructors: &ReturnedVariants<'_>,
    types: &TypeCtx,
) -> Vec<RawCellAddressReturnAlias> {
    let mut raw_aliases = RawCellAddressAliases::default();
    let mut function_aliases = FunctionAliasTable::default();
    if let Some(seed) = seed {
        raw_aliases.mark(seed);
    }
    let mut aliases = Vec::new();
    for block in &function.blocks {
        propagate_raw_address_alias_ops(
            &mut raw_aliases,
            &mut function_aliases,
            &block.ops,
            summaries,
            constructors,
            types,
        );
        if let ResourceTerminator::Return {
            value: Some(value), ..
        } = &block.terminator
        {
            for &index in parameters {
                let parameter = &function.params[index].place;
                for (mut alias, conditional) in
                    raw_aliases.projected_return_aliases_between(value, parameter)
                {
                    canonicalize_return_offsets(
                        types,
                        &function.params,
                        &raw_aliases,
                        &mut alias.left_projection,
                    );
                    canonicalize_return_offsets(
                        types,
                        &function.params,
                        &raw_aliases,
                        &mut alias.right_projection,
                    );
                    push_unique_return_alias(
                        &mut aliases,
                        return_alias_from_projected(index, alias, conditional),
                    );
                }
            }
        }
    }
    aliases
}

fn propagate_raw_address_alias_ops(
    raw_aliases: &mut RawCellAddressAliases,
    function_aliases: &mut FunctionAliasTable,
    ops: &[ResourceOp],
    summaries: &RawCellAddressReturnSummaryIndex<'_>,
    constructors: &ReturnedVariants<'_>,
    types: &TypeCtx,
) {
    for op in ops {
        propagate_raw_address_alias_op(raw_aliases, function_aliases, op, summaries, constructors, types);
    }
}

/// 復帰し得る最後の経路には、分岐前の状態をそのまま渡す。
/// すべての経路の処理後に合流するため、他の経路が参照するのは分岐前の状態に限る。
fn path_input<T: Clone + Default>(input: &mut T, last: bool) -> T {
    if last {
        core::mem::take(input)
    } else {
        input.clone()
    }
}

fn propagate_raw_address_alias_op(
    raw_aliases: &mut RawCellAddressAliases,
    function_aliases: &mut FunctionAliasTable,
    op: &ResourceOp,
    summaries: &RawCellAddressReturnSummaryIndex<'_>,
    constructors: &ReturnedVariants<'_>,
    types: &TypeCtx,
) {
    match op {
        ResourceOp::DeclareLocal {
            place, initializer, ..
        } => {
            if let Some(initializer) = initializer {
                raw_aliases.copy_alias_if_tracked(initializer, place);
                function_aliases.copy_alias(initializer, place);
            } else {
                raw_aliases.clear(place);
            }
        }
        ResourceOp::Read { source, output, .. } | ResourceOp::Move { source, output, .. } => {
            raw_aliases.copy_alias_if_tracked(source, output);
            function_aliases.copy_alias(source, output);
        }
        ResourceOp::Assign { target, value, .. } => {
            raw_aliases.prepare_i32_assignment(value, target, types);
            raw_aliases.copy_alias_if_tracked(value, target);
            function_aliases.copy_alias(value, target);
        }
        ResourceOp::RawMemory {
            operation, output, ..
        } => match operation {
            RawMemoryOp::Alloc | RawMemoryOp::Realloc => raw_aliases.mark(output),
            RawMemoryOp::Load
            | RawMemoryOp::LoadU8
            | RawMemoryOp::Store
            | RawMemoryOp::StoreU8
            | RawMemoryOp::Dealloc
            | RawMemoryOp::BulkCopy
            | RawMemoryOp::BulkMove
            | RawMemoryOp::MemorySize
            | RawMemoryOp::MemoryGrow
            | RawMemoryOp::FillBytes
            | RawMemoryOp::Fill => {}
        },
        ResourceOp::RawAddressAlias { source, target, .. } => {
            raw_aliases.copy_explicit_raw_address_alias(source, target);
        }
        ResourceOp::RawAddressView { source, target, .. } => {
            if raw_aliases.raw_address_view_source_is_known(source) {
                raw_aliases.copy_explicit_raw_address_alias(source, target);
            } else {
                raw_aliases.clear(target);
            }
        }
        ResourceOp::StorageOrigin { .. } => {}
        ResourceOp::Construct {
            output,
            kind,
            inputs,
            ..
        } => {
            raw_aliases.clear(output);
            construct_raw_cell_address_alias_fields(raw_aliases, output, kind, inputs);
            construct_function_alias_fields(function_aliases, output, kind, inputs);
        }
        ResourceOp::FunctionValue {
            output,
            identity,
            value_kind,
            ..
        } => {
            function_aliases.set_alias(output, identity.clone(), *value_kind);
        }
        ResourceOp::Call {
            output,
            target,
            args,
            effect,
            ..
        } => {
            if !matches!(
                effect,
                EffectOp::InternalAlloc { .. } | EffectOp::UnsafeMemory { .. }
            ) && !apply_direct_call_raw_alias_summary(
                raw_aliases,
                output,
                target,
                args,
                summaries,
                types,
            ) {
                raw_aliases.clear(output);
            }
        }
        ResourceOp::IndirectCall {
            output,
            callee,
            args,
            ..
        } => {
            if !apply_indirect_call_raw_alias_summary(
                raw_aliases,
                function_aliases,
                output,
                callee,
                args,
                summaries,
                types,
            ) {
                raw_aliases.clear(output);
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
            let mut variants = Vec::new();
            let mut alias_paths = Vec::new();
            let mut function_paths = Vec::new();
            let mut paths = [(then_ops, then_value), (else_ops, else_value)]
                .into_iter()
                .filter(|(_, value)| !place_is_never(types, value))
                .peekable();
            while let Some((ops, value)) = paths.next() {
                let last = paths.peek().is_none();
                let mut aliases = path_input(raw_aliases, last);
                let mut functions = path_input(function_aliases, last);
                propagate_raw_address_alias_ops(
                    &mut aliases,
                    &mut functions,
                    ops,
                    summaries,
                    constructors,
                    types,
                );
                aliases.copy_alias_if_tracked(value, output);
                functions.copy_alias(value, output);
                variants.push(constructors.tag(types, ops, value));
                alias_paths.push(aliases);
                function_paths.push(functions);
            }
            if !alias_paths.is_empty() {
                *raw_aliases =
                    RawCellAddressAliases::merge_return_paths(&alias_paths, output, &variants);
                *function_aliases = FunctionAliasTable::merge_paths(&function_paths);
            }
        }
        ResourceOp::Loop {
            condition_ops,
            body_ops,
            ..
        } => {
            propagate_raw_address_alias_ops(
                raw_aliases,
                function_aliases,
                condition_ops,
                summaries,
                constructors,
                types,
            );
            let mut body_aliases = raw_aliases.clone();
            let mut body_function_aliases = function_aliases.clone();
            propagate_raw_address_alias_ops(
                &mut body_aliases,
                &mut body_function_aliases,
                body_ops,
                summaries,
                constructors,
                types,
            );
            *raw_aliases =
                RawCellAddressAliases::merge_initialized_path_refs(&[raw_aliases, &body_aliases]);
            *function_aliases =
                FunctionAliasTable::merge_path_refs(&[function_aliases, &body_function_aliases]);
        }
        ResourceOp::Match {
            output,
            scrutinee,
            arms,
            ..
        } => {
            let mut variants = Vec::new();
            let mut alias_paths = Vec::new();
            let mut function_alias_paths = Vec::new();
            let mut paths = arms.iter().filter(|arm| !place_is_never(types, &arm.value)).peekable();
            while let Some(arm) = paths.next() {
                let last = paths.peek().is_none();
                let mut arm_aliases = path_input(raw_aliases, last);
                let mut arm_function_aliases = path_input(function_aliases, last);
                if let Some(bind_local) = &arm.bind_local {
                    if let Some(source) = match_bind_payload_place(scrutinee, arm, bind_local) {
                        arm_aliases.copy_alias_if_tracked(&source, bind_local);
                        arm_function_aliases.copy_alias(&source, bind_local);
                    } else {
                        arm_aliases.clear(bind_local);
                    }
                }
                propagate_raw_address_alias_ops(
                    &mut arm_aliases,
                    &mut arm_function_aliases,
                    &arm.ops,
                    summaries,
                    constructors,
                    types,
                );
                arm_aliases.copy_alias_if_tracked(&arm.value, output);
                arm_function_aliases.copy_alias(&arm.value, output);
                variants.push(constructors.tag(types, &arm.ops, &arm.value));
                alias_paths.push(arm_aliases);
                function_alias_paths.push(arm_function_aliases);
            }
            if !alias_paths.is_empty() {
                *raw_aliases =
                    RawCellAddressAliases::merge_return_paths(&alias_paths, output, &variants);
                *function_aliases = FunctionAliasTable::merge_paths(&function_alias_paths);
            }
        }
        ResourceOp::Expr { output, kind, .. } => {
            if !expr_kind_preserves_raw_alias(*kind)
                && !expr_output_preserves_raw_alias(types, *kind, output)
            {
                raw_aliases.clear(output);
            }
        }
        ResourceOp::Borrow { source, output, .. } => {
            raw_aliases.mark(output);
            let target = reference_target_place(output, source.ty);
            raw_aliases.copy_alias_if_tracked(source, &target);
        }
        ResourceOp::Drop { place, .. } => raw_aliases.clear(place),
        ResourceOp::CallEffect { .. }
        | ResourceOp::EndScope { .. }
        | ResourceOp::CollectionSlotLifecycle { .. }
        | ResourceOp::CollectionStorageRelocate { .. }
        | ResourceOp::CollectionSlotDropTraversal { .. }
        | ResourceOp::CollectionSlotTransformRange { .. } => {}
    }
}

fn return_alias_from_projected(
    parameter_index: usize,
    alias: ProjectedRawCellAddressAlias,
    conditional: bool,
) -> RawCellAddressReturnAlias {
    RawCellAddressReturnAlias {
        conditional,
        parameter_index,
        parameter_projection: alias.right_projection,
        parameter_ty: alias.right_ty,
        return_projection: alias.left_projection,
        return_ty: alias.left_ty,
    }
}

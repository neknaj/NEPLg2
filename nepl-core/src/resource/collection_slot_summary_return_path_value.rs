extern crate alloc;

use alloc::vec::Vec;

use super::collection_slot_summary_model::CollectionSlotLifecycleReturnPath;
use super::collection_slot_summary_projection::summary_suffix_for_params;
use super::collection_slot_summary_return_model::CollectionSlotLifecycleReturnTransfer;
use super::collection_slot_summary_return_path_call::{
    collect_return_paths_from_call_summary, collect_return_paths_from_indirect_call_summary,
};
use super::collection_slot_summary_return_path_control::{
    return_value_branch_arm_start, return_value_is_never,
};
use super::collection_slot_summary_return_path_model::{push_return_path, ReturnPathBuildState};
use super::collection_slot_summary_return_path_slots::collect_return_slots_for_value;
use super::collection_slot_summary_return_path_state::return_path_states_after_ops;
use super::collection_slot_summary_return_range::collect_return_ranges_for_value;
use super::collection_slot_summary_return_unique::{
    push_return_range, push_return_slot, push_return_transfer,
};
use super::collection_slot_summary_target::summary_place_for_params_with_aliases;
use super::i32_scalar_return_facts::collect_i32_scalar_return_facts_for_value_suffix_cached;
use super::initialized::ResourceCheckEngine;
use super::model::{AggregateKind, Place, PlaceProjection, ResourceLocal, ResourceOp};
use super::owner_summary_i32_condition_leaf::I32LeafProjectionCache;
use super::place_utils::{construct_aggregate_field_place, place_suffix_after_prefix};
use super::variant_name::normalize_variant_name;

/// 同一の入口状態から同一の命令列をたどる場合に限り、直前の計算結果を再利用する。
/// 分岐の各節は異なる入口状態を持つため、それぞれ独立に解析する。
struct ReturnPathPrefix<'a> {
    ops: &'a [ResourceOp],
    start: ReturnPathBuildState,
    cursor: usize,
    states: Vec<ReturnPathBuildState>,
}

impl ReturnPathPrefix<'_> {
    fn before(
        &mut self,
        engine: &ResourceCheckEngine<'_>,
        params: &[ResourceLocal],
        end: usize,
    ) -> &[ReturnPathBuildState] {
        if end == 0 {
            return core::slice::from_ref(&self.start);
        }
        if end < self.cursor || self.cursor == 0 {
            self.states =
                return_path_states_after_ops(engine, params, self.start.clone(), &self.ops[..end]);
        } else if end > self.cursor {
            let suffix = &self.ops[self.cursor..end];
            self.states = core::mem::take(&mut self.states)
                .into_iter()
                .flat_map(|path| return_path_states_after_ops(engine, params, path, suffix))
                .collect();
        }
        self.cursor = end;
        &self.states
    }
}

pub(super) fn collect_return_paths_from_value_to_suffix(
    out: &mut Vec<CollectionSlotLifecycleReturnPath>,
    engine: &ResourceCheckEngine<'_>,
    params: &[ResourceLocal],
    start: ReturnPathBuildState,
    ops: &[ResourceOp],
    value: &Place,
    target_suffix: &[PlaceProjection],
    target_ty: crate::types::TypeId,
    leaf_cache: &mut I32LeafProjectionCache,
) {
    let mut prefix = ReturnPathPrefix {
        ops,
        start,
        cursor: 0,
        states: Vec::new(),
    };
    collect_prefix_value(
        out,
        engine,
        params,
        &mut prefix,
        ops.len(),
        value,
        target_suffix,
        target_ty,
        leaf_cache,
    );
}

fn collect_prefix_value(
    out: &mut Vec<CollectionSlotLifecycleReturnPath>,
    engine: &ResourceCheckEngine<'_>,
    params: &[ResourceLocal],
    prefix: &mut ReturnPathPrefix<'_>,
    end: usize,
    value: &Place,
    target_suffix: &[PlaceProjection],
    target_ty: crate::types::TypeId,
    leaf_cache: &mut I32LeafProjectionCache,
) {
    if collect_return_paths_from_value_producer(
        out,
        engine,
        params,
        prefix,
        end,
        value,
        target_suffix,
        leaf_cache,
    ) {
        return;
    }
    let ops = &prefix.ops[..end];
    for path in prefix.before(engine, params, end) {
        collect_direct_return_path(
            out,
            engine,
            params,
            path,
            ops,
            value,
            target_suffix,
            target_ty,
            leaf_cache,
        );
    }
}

fn collect_direct_return_path(
    out: &mut Vec<CollectionSlotLifecycleReturnPath>,
    engine: &ResourceCheckEngine<'_>,
    params: &[ResourceLocal],
    path: &ReturnPathBuildState,
    ops: &[ResourceOp],
    value: &Place,
    target_suffix: &[PlaceProjection],
    target_ty: crate::types::TypeId,
    leaf_cache: &mut I32LeafProjectionCache,
) {
    let mut return_transfers = Vec::new();
    let mut return_slots = Vec::new();
    let mut return_ranges = Vec::new();
    let canonical_value = path
        .state
        .raw_aliases
        .canonicalize_owner_cell_address(value);
    if let Some(source) =
        summary_place_for_params_with_aliases(params, &path.state.raw_aliases, &canonical_value)
    {
        if let Some(target_suffix) = summary_suffix_for_params(params, target_suffix) {
            push_return_transfer(
                &mut return_transfers,
                CollectionSlotLifecycleReturnTransfer {
                    source,
                    target_suffix,
                    target_ty,
                },
            );
        }
    }
    if !path.transfers.is_empty() {
        let mut candidates = path.state.raw_aliases.prefix_aliases_for(value);
        candidates.push(value.clone());
        for (target, source) in &path.transfers {
            let Some(suffix) = candidates
                .iter()
                .find_map(|v| place_suffix_after_prefix(target, v))
            else {
                continue;
            };
            let mut nested = target_suffix.to_vec();
            nested.extend(suffix);
            let Some(target_suffix) = summary_suffix_for_params(params, &nested) else {
                continue;
            };
            push_return_transfer(
                &mut return_transfers,
                CollectionSlotLifecycleReturnTransfer {
                    source: source.clone(),
                    target_suffix,
                    target_ty: target.ty,
                },
            );
        }
    }
    super::collection_slot_summary_return_value::collect_return_transfers_from_storage_relocates(
        &mut return_transfers,
        engine.types,
        params,
        &path.state,
        ops,
        value,
        target_suffix,
    );
    collect_return_slots_for_value(
        &mut return_slots,
        engine.types,
        params,
        &path.state,
        value,
        target_suffix,
    );
    collect_return_ranges_for_value(
        &mut return_ranges,
        params,
        &path.state,
        value,
        target_suffix,
    );
    let has_lifecycle_facts = !path.ops.is_empty()
        || !return_transfers.is_empty()
        || !return_slots.is_empty()
        || !return_ranges.is_empty();
    if has_lifecycle_facts {
        // collection return path は lifecycle fact を運ぶための構造であり、
        // scalar fact だけの path は後段で破棄される。先に lifecycle fact の有無を
        // 判定してから i32 fact を集めることで、Result/branch の多い関数で不要な
        // scalar projection 展開を繰り返さない。
        let i32_scalar_facts = collect_i32_scalar_return_facts_for_value_suffix_cached(
            params,
            engine.types,
            &path.state.raw_aliases,
            value,
            target_suffix,
            leaf_cache,
            Some(engine.function),
        );
        push_return_path(
            out,
            CollectionSlotLifecycleReturnPath {
                return_variant: None,
                preconditions: path.preconditions.clone(),
                ops: path.ops.clone(),
                return_transfers,
                return_slots,
                return_ranges,
                i32_scalar_facts,
            },
        );
    }
}

fn collect_return_paths_from_value_producer(
    out: &mut Vec<CollectionSlotLifecycleReturnPath>,
    engine: &ResourceCheckEngine<'_>,
    params: &[ResourceLocal],
    prefix: &mut ReturnPathPrefix<'_>,
    end: usize,
    value: &Place,
    target_suffix: &[PlaceProjection],
    leaf_cache: &mut I32LeafProjectionCache,
) -> bool {
    for index in (0..end).rev() {
        match &prefix.ops[index] {
            ResourceOp::Construct {
                output,
                kind,
                inputs,
                ..
            } if output == value => {
                let mut construct_paths = Vec::new();
                for (input_index, input) in inputs.iter().enumerate() {
                    let field = construct_aggregate_field_place(output, kind, input_index, input);
                    let Some(field_suffix) = place_suffix_after_prefix(&field, output) else {
                        continue;
                    };
                    let mut nested_target_suffix = target_suffix.to_vec();
                    nested_target_suffix.extend(field_suffix);
                    collect_prefix_value(
                        &mut construct_paths,
                        engine,
                        params,
                        prefix,
                        index,
                        input,
                        &nested_target_suffix,
                        input.ty,
                        leaf_cache,
                    );
                }
                let returned_variant = match kind {
                    AggregateKind::Enum { variant, .. } if target_suffix.is_empty() => {
                        Some(normalize_variant_name(variant))
                    }
                    _ => None,
                };
                collect_construct_output_return_ranges(
                    &mut construct_paths,
                    engine,
                    params,
                    prefix.before(engine, params, index + 1),
                    output,
                    target_suffix,
                    returned_variant.is_some(),
                    leaf_cache,
                );
                if let Some(variant) = returned_variant {
                    for path in &mut construct_paths {
                        path.return_variant = Some(variant.clone());
                    }
                }
                push_merged_construct_return_paths(out, construct_paths);
                return true;
            }
            ResourceOp::Branch {
                output,
                condition_fact,
                then_ops,
                then_value,
                else_ops,
                else_value,
                ..
            } if output == value => {
                for branch_start in prefix.before(engine, params, index) {
                    if !return_value_is_never(engine, then_value) {
                        collect_return_paths_from_value_to_suffix(
                            out,
                            engine,
                            params,
                            return_value_branch_arm_start(
                                engine,
                                params,
                                branch_start.clone(),
                                condition_fact.as_ref().map(|fact| (fact, true)),
                            ),
                            then_ops,
                            then_value,
                            target_suffix,
                            value.ty,
                            leaf_cache,
                        );
                    }
                    if !return_value_is_never(engine, else_value) {
                        collect_return_paths_from_value_to_suffix(
                            out,
                            engine,
                            params,
                            return_value_branch_arm_start(
                                engine,
                                params,
                                branch_start.clone(),
                                condition_fact.as_ref().map(|fact| (fact, false)),
                            ),
                            else_ops,
                            else_value,
                            target_suffix,
                            value.ty,
                            leaf_cache,
                        );
                    }
                }
                return true;
            }
            ResourceOp::Match {
                output,
                scrutinee,
                arms,
                ..
            } if output == value => {
                for match_start in prefix.before(engine, params, index) {
                    for arm in arms {
                        if return_value_is_never(engine, &arm.value) {
                            continue;
                        }
                        let Some(arm_state) =
                            super::collection_slot_summary_match_state::collection_slot_summary_match_arm_entry_state(
                                engine,
                                &match_start.state,
                                scrutinee,
                                arm,
                            )
                        else {
                            continue;
                        };
                        collect_return_paths_from_value_to_suffix(
                            out,
                            engine,
                            params,
                            ReturnPathBuildState {
                                state: arm_state,
                                transfers: match_start.transfers.clone(),
                                preconditions: match_start.preconditions.clone(),
                                ops: match_start.ops.clone(),
                            },
                            &arm.ops,
                            &arm.value,
                            target_suffix,
                            value.ty,
                            leaf_cache,
                        );
                    }
                }
                return true;
            }
            ResourceOp::DeclareLocal {
                place,
                initializer: Some(initializer),
                ..
            } if place == value => {
                collect_prefix_value(
                    out,
                    engine,
                    params,
                    prefix,
                    index,
                    initializer,
                    target_suffix,
                    value.ty,
                    leaf_cache,
                );
                return true;
            }
            ResourceOp::Read { source, output, .. } | ResourceOp::Move { source, output, .. }
                if output == value =>
            {
                collect_prefix_value(
                    out,
                    engine,
                    params,
                    prefix,
                    index,
                    source,
                    target_suffix,
                    value.ty,
                    leaf_cache,
                );
                return true;
            }
            ResourceOp::Assign {
                target,
                value: assigned,
                ..
            } if target == value => {
                collect_prefix_value(
                    out,
                    engine,
                    params,
                    prefix,
                    index,
                    assigned,
                    target_suffix,
                    value.ty,
                    leaf_cache,
                );
                return true;
            }
            ResourceOp::Call {
                output,
                target,
                args,
                ..
            } if output == value => {
                for callsite in prefix.before(engine, params, index) {
                    collect_return_paths_from_call_summary(
                        out,
                        engine,
                        params,
                        callsite,
                        args,
                        target,
                        target_suffix,
                    );
                }
                return true;
            }
            ResourceOp::IndirectCall {
                output,
                callee,
                args,
                ..
            } if output == value => {
                for callsite in prefix.before(engine, params, index) {
                    collect_return_paths_from_indirect_call_summary(
                        out,
                        engine,
                        params,
                        callsite,
                        callee,
                        args,
                        target_suffix,
                    );
                }
                return true;
            }
            ResourceOp::Expr { output, .. } if output == value => {}
            ResourceOp::Borrow { output, .. }
            | ResourceOp::FunctionValue { output, .. }
            | ResourceOp::RawMemory { output, .. }
                if output == value =>
            {
                return true;
            }
            // 返す値の保存先が変わった時点で遡及を止め、変更後の所有者を参照する。
            ResourceOp::CollectionStorageRelocate { new_storage, .. }
                if place_suffix_after_prefix(new_storage, value).is_some() =>
            {
                return false;
            }
            ResourceOp::RawAddressAlias { target, .. }
            | ResourceOp::RawAddressView { target, .. }
            | ResourceOp::StorageOrigin { target, .. }
                if target == value =>
            {
                return false;
            }
            ResourceOp::DeclareLocal {
                place,
                initializer: None,
                ..
            } if place == value => return true,
            ResourceOp::Expr { .. }
            | ResourceOp::DeclareLocal { .. }
            | ResourceOp::Read { .. }
            | ResourceOp::Assign { .. }
            | ResourceOp::Borrow { .. }
            | ResourceOp::Move { .. }
            | ResourceOp::Drop { .. }
            | ResourceOp::EndScope { .. }
            | ResourceOp::CallEffect { .. }
            | ResourceOp::FunctionValue { .. }
            | ResourceOp::Call { .. }
            | ResourceOp::IndirectCall { .. }
            | ResourceOp::RawMemory { .. }
            | ResourceOp::RawAddressAlias { .. }
            | ResourceOp::RawAddressView { .. }
            | ResourceOp::StorageOrigin { .. }
            | ResourceOp::CollectionSlotLifecycle { .. }
            | ResourceOp::CollectionStorageRelocate { .. }
            | ResourceOp::CollectionSlotDropTraversal { .. }
            | ResourceOp::CollectionSlotTransformRange { .. }
            | ResourceOp::Construct { .. }
            | ResourceOp::Branch { .. }
            | ResourceOp::Loop { .. }
            | ResourceOp::Match { .. } => {}
        }
    }
    false
}

fn collect_construct_output_return_ranges(
    out: &mut Vec<CollectionSlotLifecycleReturnPath>,
    engine: &ResourceCheckEngine<'_>,
    params: &[ResourceLocal],
    paths: &[ReturnPathBuildState],
    output: &Place,
    target_suffix: &[PlaceProjection],
    returned_variant: bool,
    leaf_cache: &mut I32LeafProjectionCache,
) {
    let single_path = paths.len() == 1;
    for path in paths {
        let mut return_ranges = Vec::new();
        collect_return_ranges_for_value(
            &mut return_ranges,
            params,
            &path.state,
            output,
            target_suffix,
        );
        let has_lifecycle_facts = !path.ops.is_empty() || !return_ranges.is_empty();
        // 再確保した領域は引数から直接指せないが、返す要素数は元の長さに
        // 依存する。variant に付随する値の関係を呼び出し側の範囲検査まで運ぶ。
        if !has_lifecycle_facts && !returned_variant {
            // 引数から領域や容量を引き継ぐ集成値には、定数の長さも対応付ける。
            // フィールド単独では定数の戻り経路を作らない。条件で区別できない
            // 複数の入力経路がある場合は、特定の経路の値を他の経路に適用しない。
            let inherits_fields = single_path
                && out.iter().any(|field| {
                    field.ops == path.ops
                        && field.preconditions == path.preconditions
                        && field.return_variant.is_none()
                });
            if !inherits_fields {
                continue;
            }
        }
        let i32_scalar_facts = collect_i32_scalar_return_facts_for_value_suffix_cached(
            params,
            engine.types,
            &path.state.raw_aliases,
            output,
            target_suffix,
            leaf_cache,
            Some(engine.function),
        );
        push_return_path(
            out,
            CollectionSlotLifecycleReturnPath {
                return_variant: None,
                preconditions: path.preconditions.clone(),
                ops: path.ops.clone(),
                return_transfers: Vec::new(),
                return_slots: Vec::new(),
                return_ranges,
                i32_scalar_facts,
            },
        );
    }
}

fn push_merged_construct_return_paths(
    out: &mut Vec<CollectionSlotLifecycleReturnPath>,
    paths: Vec<CollectionSlotLifecycleReturnPath>,
) {
    let mut merged_paths = Vec::new();
    for path in paths {
        if let Some(existing) =
            merged_paths
                .iter_mut()
                .find(|existing: &&mut CollectionSlotLifecycleReturnPath| {
                    existing.ops == path.ops
                        && existing.preconditions == path.preconditions
                        && existing.return_variant == path.return_variant
                })
        {
            for transfer in path.return_transfers {
                push_return_transfer(&mut existing.return_transfers, transfer);
            }
            for slot in path.return_slots {
                push_return_slot(&mut existing.return_slots, slot);
            }
            for range in path.return_ranges {
                push_return_range(&mut existing.return_ranges, range);
            }
            existing.i32_scalar_facts.extend(path.i32_scalar_facts);
        } else {
            push_return_path(&mut merged_paths, path);
        }
    }
    for path in merged_paths {
        push_return_path(out, path);
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;
    use alloc::vec::Vec;

    use crate::types::TypeId;

    use super::super::collection_slot_summary_model::CollectionSlotLifecycleReturnPath;
    use super::super::collection_slot_summary_return_model::{
        CollectionSlotLifecyclePathPrecondition, CollectionSlotLifecyclePathPreconditionOperand,
    };
    use super::super::i32_scalar_return_facts::{I32ScalarReturnConstant, I32ScalarReturnFacts};
    use super::super::model::I32ValueCondition;
    use super::*;

    /// construct の field ごとの return path は同じ path 条件に属する場合だけ合流する。
    ///
    /// 分岐由来の path を `ops` だけで合流すると、相互排他的な precondition の scalar fact
    /// が同じ return path に混ざり、caller 側で条件不明のまま同時に適用されてしまう。
    #[test]
    fn construct_return_path_merge_keeps_distinct_preconditions_separate() {
        let scalar_ty = TypeId(1);
        let mut out = Vec::new();

        push_merged_construct_return_paths(
            &mut out,
            vec![
                scalar_path_with_condition(scalar_ty, I32ValueCondition::EqZero, 0),
                scalar_path_with_condition(scalar_ty, I32ValueCondition::NeZero, 1),
            ],
        );

        assert_eq!(
            out.len(),
            2,
            "相互排他的な return path の scalar fact を同じ construct path に合流してはならない"
        );
    }

    #[test]
    fn construct_paths_merge_fields_when_an_earlier_condition_differs() {
        let ty = TypeId(1);
        let zero = scalar_path_with_condition(ty, I32ValueCondition::EqZero, 0);
        let nonzero = scalar_path_with_condition(ty, I32ValueCondition::NeZero, 1);
        let mut other_field = nonzero.clone();
        other_field.i32_scalar_facts = I32ScalarReturnFacts::default();
        let mut out = Vec::new();
        push_merged_construct_return_paths(&mut out, vec![zero, other_field, nonzero]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].i32_scalar_facts.constants[0].value, 1);
    }

    fn scalar_path_with_condition(
        scalar_ty: TypeId,
        condition: I32ValueCondition,
        value: i32,
    ) -> CollectionSlotLifecycleReturnPath {
        CollectionSlotLifecycleReturnPath {
            return_variant: None,
            preconditions: vec![CollectionSlotLifecyclePathPrecondition::I32Condition {
                operand: CollectionSlotLifecyclePathPreconditionOperand::KnownI32 {
                    value: 0,
                    ty: scalar_ty,
                },
                condition,
            }],
            ops: Vec::new(),
            return_transfers: Vec::new(),
            return_slots: Vec::new(),
            return_ranges: Vec::new(),
            i32_scalar_facts: I32ScalarReturnFacts {
                constants: vec![I32ScalarReturnConstant {
                    return_projection: Vec::new(),
                    scalar_ty,
                    value,
                }],
                ..I32ScalarReturnFacts::default()
            },
        }
    }
}

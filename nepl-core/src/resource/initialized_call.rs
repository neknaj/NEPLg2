extern crate alloc;

use alloc::vec::Vec;

use super::cell_state::CellTable;
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::collection_slot_storage_carrier::type_can_carry_collection_slot_storage;
use super::compiler_memory_place::mem_ptr_raw_field_place;
use super::function_alias::FunctionAliasTable;
use super::i32_call_facts::record_direct_call_i32_facts;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_call_args::discard_call_arg_loaded_value_origins;
use super::initialized_call_effect::direct_call_invalidates_result;
use super::initialized_path_state::{ResourceCheckState, ResourcePathAlternatives};
use super::initialized_path_state_merge::merge_path_alternatives_into;
use super::initialized_scalar_flow::apply_direct_call_i32_scalar_summary;
use super::initialized_str_layout::seed_str_storage_layout;
use super::initialized_variant::PendingVariantRawCellInitializations;
use super::model::{CellState, EffectOp, Place, PlaceProjection, ResourceCallTarget};
use super::owner_summary_owner_token_type::type_contains_owner_token;
use super::raw_realloc::PendingRawReallocs;
use super::report::ResourceCheckOperation;
use super::scalar_primitive::I32ArithmeticPrimitive;
use crate::resource_primitives::type_is_owner_token;
use crate::types::{TypeCtx, TypeId, TypeKind};

/// トークンを取り出す射影では構造体側の型変数が残ることがある。
/// 構造体の値をそのまま返すときは入出力の具体型が一致する必要がある。
fn transfers_owner(types: &TypeCtx, source: TypeId, result: TypeId) -> bool {
    if super::collection_slot_owner_carrier::type_carries_collection_slot_owner(types, result) {
        return false;
    }
    if type_is_owner_token(types, result) {
        return type_is_owner_token(types, source)
            && super::type_pattern::type_pattern_matches(types, source, result);
    }
    let result = types.resolve_named_type_id(types.resolve_id(result));
    !matches!(types.get_ref(result), TypeKind::Reference(_, _))
        && types.same_type(source, result)
        && type_contains_owner_token(types, result)
}

impl ResourceCheckEngine<'_> {
    pub(super) fn check_direct_call(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &mut RawCellAddressAliases,
        function_aliases: &FunctionAliasTable,
        pending_reallocs: &mut PendingRawReallocs,
        variant_initializations: &mut PendingVariantRawCellInitializations,
        output: &Place,
        target: &ResourceCallTarget,
        args: &[Place],
        effect: &EffectOp,
        span: crate::span::Span,
    ) {
        if let Some(states) = self.check_direct_call_paths(
            cells,
            collection_slots,
            raw_aliases,
            function_aliases,
            pending_reallocs,
            variant_initializations,
            output,
            target,
            args,
            effect,
            span,
        ) {
            let alternatives = states.into_iter().map(|(_, state)| state).collect();
            self.path_alternatives =
                ResourcePathAlternatives::from_states_preserving_result_variants(
                    alternatives,
                    output,
                );
        } else if let ResourceCallTarget::User { name, .. } = target {
            // ポインタは別名なので、どの引数を選んだかに応じて後続の読み書き先が変わる。
            if !crate::resource_primitives::type_is_raw_pointer(self.types, output.ty) {
                return;
            }
            let Some(indices) = self.raw_init_summaries.selected_parameters(name) else {
                return;
            };
            let mut paths = Vec::new();
            for &index in indices {
                let Some(input) = args.get(index) else {
                    return;
                };
                let mut aliases = raw_aliases.clone();
                aliases.clear(output);
                aliases.copy_alias_if_tracked(input, output);
                paths.push(ResourceCheckState::new(
                    cells.clone(),
                    collection_slots.clone(),
                    aliases,
                    function_aliases.clone(),
                    pending_reallocs.clone(),
                    variant_initializations.clone(),
                ));
            }
            self.path_alternatives =
                ResourcePathAlternatives::from_states_preserving_result_variants(paths, output);
        }
    }

    /// 各状態と、それを生成した呼び出し先の戻り経路を対応付ける。
    /// 呼び出し側の要約を作るときは、状態の統合前に同じ経路の操作を取り出す。
    pub(super) fn check_direct_call_paths(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &mut RawCellAddressAliases,
        function_aliases: &FunctionAliasTable,
        pending_reallocs: &mut PendingRawReallocs,
        variant_initializations: &mut PendingVariantRawCellInitializations,
        output: &Place,
        target: &ResourceCallTarget,
        args: &[Place],
        effect: &EffectOp,
        span: crate::span::Span,
    ) -> Option<alloc::vec::Vec<(usize, ResourceCheckState)>> {
        if direct_call_invalidates_result(self.types, effect, args) {
            pending_reallocs.clear_result(output);
            variant_initializations.clear_result(output);
            return None;
        }
        // ここで選べるタグがすべて Never に到達する場合には後続の経路がない。
        if let (ResourceCallTarget::User { name, .. }, [input]) = (target, args) {
            if self
                .raw_init_summaries
                .returning_arm(name)
                .is_some_and(|arm| {
                    !variant_initializations.match_arm_reachable(input, &arm.pattern)
                })
            {
                return Some(alloc::vec::Vec::new());
            }
        }
        if !self.consume_args(cells, args, ResourceCheckOperation::CallArgument, span) {
            return None;
        }
        discard_call_arg_loaded_value_origins(cells, args);
        let forwarded = self.forwarded_host_memory_call(target, effect, args);
        let (io_effect, io_args) = forwarded.as_ref()
            .map_or((effect, args), |(op, places)| (op, places.as_slice()));
        let external_inputs_available =
            self.ensure_external_io_initialized_inputs(cells, raw_aliases, io_effect, io_args, span);
        if !external_inputs_available {
            raw_aliases.clear(output);
            pending_reallocs.clear_result(output);
            variant_initializations.clear_result(output);
            return None;
        }
        cells.mark_initialized(output);
        self.apply_external_io_initialized_effect(cells, raw_aliases, io_effect, io_args);
        let mappings = super::initialized_alias_flow_apply::direct_return_mappings(
            Some(raw_aliases),
            output,
            target,
            args,
            self.raw_alias_summaries,
            self.types,
        );
        let selected = super::initialized_alias_flow_apply::selected_return_mappings(
            self.types, self.raw_init_summaries, self.i32_scalar_summaries,
            raw_aliases, output, target, args, &mappings,
        );
        let constructed = selected.is_some();
        let mappings = selected.unwrap_or(mappings);
        // 所有者を戻り値へ移す前に、呼び出し時点で証明された範囲を取得する。
        let prefixes = super::initialized_prefix_proof::returned_ranges_for_call(
            self, cells, raw_aliases, output, target, args, &mappings,
        );
        let mut retired = Vec::new();
        if !self.transfer_selected_owners(cells, raw_aliases, output, target, args) {
            if super::initialized_alias_flow_apply::apply_mappings(raw_aliases, &mappings) {
                if constructed || (!prefixes.ranges.is_empty() && mappings.iter().all(|mapping| {
                    !mapping.conditional && mapping.target != *output
                })) {
                    self.transfer_returned_fields(
                        cells, raw_aliases, output, args, &mappings, &mut retired,
                    );
                } else {
                    self.transfer_returned_storage(
                        cells, raw_aliases, output, args, &mappings, &mut retired,
                    );
                }
                if let (ResourceCallTarget::User { name, .. }, [argument], [mapping]) =
                    (target, args, mappings.as_slice())
                {
                    if mapping.conditional
                        && self.raw_init_summaries.read_inputs(name)
                            .and_then(|body| body.nullable_projection(self.types))
                            .is_some_and(|path| mapping.source.suffix_after(argument) == Some(path))
                        && mapping.target == mem_ptr_raw_field_place(self.types, output, self.types.i32())
                    {
                        raw_aliases.remember_nonzero_read(&mapping.source, &mapping.target);
                    }
                }
            } else {
                raw_aliases.clear(output);
            }
        }
        apply_direct_call_i32_scalar_summary(
            raw_aliases,
            output,
            target,
            args,
            self.i32_scalar_summaries,
            self.types,
        );
        for source in &retired {
            raw_aliases.clear_scalar_facts(source);
        }
        let release_requirements_ok = self.apply_call_raw_cell_initialization_summary(
            cells,
            collection_slots,
            raw_aliases,
            function_aliases,
            variant_initializations,
            output,
            target,
            args,
            effect,
            span,
        );
        if !release_requirements_ok {
            raw_aliases.clear(output);
            pending_reallocs.clear_result(output);
            variant_initializations.clear_result(output);
        } else {
            if !prefixes.ranges.is_empty() {
                let scalar_aliases = match target {
                    ResourceCallTarget::User { name, .. } => self.i32_scalar_summaries.get(name)
                        .map(|summary| summary.facts.aliases.as_slice()).unwrap_or_default(),
                    _ => &[],
                };
                super::initialized_summary_apply_return::apply_return_byte_ranges(
                    self.types, cells, raw_aliases, output, args, &[], &[], &prefixes.ranges,
                    scalar_aliases,
                );
                prefixes.apply_counts(self.types, raw_aliases, output);
            }
            record_direct_call_i32_facts(raw_aliases, target, output, args);
            if I32ArithmeticPrimitive::from_resource_call_target(target)
                == Some(I32ArithmeticPrimitive::Add)
            {
                if let [left, right] = args {
                    cells.record_initialized_byte_sum(raw_aliases, output, left, right);
                }
            }
        }
        let return_path_states = self.apply_call_collection_slot_lifecycle_summary(
            cells,
            collection_slots,
            raw_aliases,
            variant_initializations,
            output,
            target,
            args,
            span,
        );
        seed_str_storage_layout(self.types, cells, raw_aliases, output);
        pending_reallocs.clear_result(output);
        // return path summary が存在する場合、空集合にも意味がある。
        // call-site の concrete variant 条件に合う通常復帰 path がないときは、
        // その feasible path 自体を後続検査から外す必要がある。
        let paths = return_path_states?;
        Some(
            paths
                .into_iter()
                .map(|mut state| {
                    seed_str_storage_layout(
                        self.types,
                        &mut state.cells,
                        &mut state.raw_aliases,
                        output,
                    );
                    (
                        state.path_index,
                        ResourceCheckState::new(
                            state.cells,
                            state.collection_slots,
                            state.raw_aliases,
                            function_aliases.clone(),
                            pending_reallocs.clone(),
                            state.variant_initializations,
                        ),
                    )
                })
                .collect(),
        )
    }

    /// 候補のいずれを受け取っても初期化済みの範囲だけを引き継ぐ。
    fn transfer_selected_owners(
        &self,
        cells: &mut CellTable,
        aliases: &mut RawCellAddressAliases,
        output: &Place,
        target: &ResourceCallTarget,
        args: &[Place],
    ) -> bool {
        let ResourceCallTarget::User { name, .. } = target else {
            return false;
        };
        let Some(indices) = self.raw_init_summaries.selected_parameters(name) else {
            return false;
        };
        if crate::resource_primitives::type_is_raw_pointer(self.types, output.ty) {
            return false;
        }
        let mut paths = Vec::with_capacity(indices.len());
        for &index in indices {
            let Some(input) = args.get(index) else {
                return false;
            };
            let mut path = cells.clone();
            path.rekey_raw_cells(input, output);
            paths.push(path);
        }
        *cells = CellTable::merge_paths(&paths);
        aliases.clear(output);
        true
    }

    /// 構造体や列挙型に移した引数も、対応が一意なら格納先から範囲を参照できる。
    /// 同じ入力が複数の射影に現れる場合と、借用を介する場合は移設しない。
    fn transfer_returned_fields(
        &self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        output: &Place,
        args: &[Place],
        mappings: &[super::initialized_alias_flow_apply::ReturnMapping],
        retired: &mut Vec<Place>,
    ) {
        if self.types.is_copy(output.ty) {
            return;
        }
        let fixed_field = |target: &Place| {
            target.suffix_after(output).is_some_and(|path| {
                !path.is_empty() && path.iter().all(|step| matches!(
                    step,
                    PlaceProjection::Field { .. } | PlaceProjection::TupleField { .. }
                        | PlaceProjection::EnumPayload { .. }
                ))
            })
        };
        for mapping in mappings {
            if mapping.conditional
                || !fixed_field(&mapping.target)
                || !args.iter().any(|input| {
                    mapping.source.suffix_after(input).is_some_and(|path| {
                        path.iter().all(|step| matches!(
                            step, PlaceProjection::Field { .. } | PlaceProjection::TupleField { .. }
                        ))
                    }) && matches!(cells.availability_state(input), CellState::Moved)
                })
                || !transfers_owner(self.types, mapping.source.ty, mapping.target.ty)
                || mappings.iter().any(|other| {
                    (other.source != mapping.source || other.target != mapping.target)
                        && (other.source.suffix_after(&mapping.source).is_some()
                            || mapping.source.suffix_after(&other.source).is_some()
                            || other.target.suffix_after(&mapping.target).is_some()
                            || mapping.target.suffix_after(&other.target).is_some())
                })
            {
                continue;
            }
            cells.rekey_raw_cells(&mapping.source, &mapping.target);
            raw_aliases.move_returned_owner_aliases(&mapping.source, &mapping.target, retired);
        }
        // 所有領域と長さが別の実引数に由来するときは、両方の移設後に成立する
        // 範囲を記録する。以後の合流では呼び出し時の一時値に依存しない。
        let mut transferred = Vec::new();
        for range in cells.initialized_raw_byte_ranges() {
            if range.address.suffix_after(output).is_none()
                || self.types.resolve_id(range.count.ty) != self.types.i32()
            {
                continue;
            }
            for mapping in mappings {
                if !mapping.conditional
                    && mapping.source == range.count
                    && args.contains(&mapping.source)
                    && self.types.resolve_id(mapping.target.ty) == self.types.i32()
                    && fixed_field(&mapping.target)
                {
                    let mut projected = range.clone();
                    projected.count = mapping.target.clone();
                    transferred.push(projected);
                }
            }
        }
        cells.extend_initialized_raw_byte_ranges(transferred);
    }

    /// 引数の所有者をそのまま返した場合、復帰後に参照できるのは戻り値の側である。
    /// 元の変数の移動記録を保ち、格納場所と初期化範囲を戻り値に引き継ぐ。
    fn transfer_returned_storage(
        &self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        output: &Place,
        args: &[Place],
        mappings: &[super::initialized_alias_flow_apply::ReturnMapping],
        retired: &mut Vec<Place>,
    ) {
        if self.types.is_copy(output.ty) {
            return;
        }
        // 別名を正規化すると移動前の変数に遡るため、移動元には呼び出し時の
        // 引数の射影を使う。複数の引数の一部だけに対応する場合は除外する。
        if let Some(mapping) = mappings.iter().find(|m| {
            !m.conditional
                && m.target == *output
                && !m
                    .source
                    .projections
                    .iter()
                    .any(|p| matches!(p, PlaceProjection::Deref))
                && transfers_owner(self.types, m.source.ty, output.ty)
        }) {
            cells.rekey_raw_cells(&mapping.source, output);
            raw_aliases.move_returned_owner_aliases(&mapping.source, output, retired);
            return;
        }
        let source = raw_aliases.canonicalize(output);
        if source == *output
            || !args.contains(&source)
            || self.types.resolve_id(source.ty) != self.types.resolve_id(output.ty)
            || !matches!(cells.availability_state(&source), CellState::Moved)
            || !type_can_carry_collection_slot_storage(self.types, output.ty)
        {
            return;
        }
        cells.rekey_raw_cells(&source, output);
        raw_aliases.move_returned_owner_aliases(&source, output, retired);
    }

    pub(super) fn check_indirect_call(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &mut CollectionSlotStateTable,
        raw_aliases: &mut RawCellAddressAliases,
        function_aliases: &mut FunctionAliasTable,
        pending_reallocs: &mut PendingRawReallocs,
        variant_initializations: &mut PendingVariantRawCellInitializations,
        output: &Place,
        callee: &Place,
        args: &[Place],
        effect: &EffectOp,
        span: crate::span::Span,
    ) {
        if !self.ensure_available(cells, callee, ResourceCheckOperation::IndirectCallee, span) {
            return;
        }
        let functions = function_aliases.function_symbols(callee);
        let target = |name: &str| ResourceCallTarget::User {
            name: name.into(),
            scalar: None,
            non_owning_address_view: false,
            type_args: alloc::vec::Vec::new(),
        };
        if functions.is_empty() {
            if !self.consume_args(cells, args, ResourceCheckOperation::CallArgument, span) {
                return;
            }
            discard_call_arg_loaded_value_origins(cells, args);
            cells.mark_initialized(output);
            raw_aliases.clear(output);
            collection_slots.clear_storage_prefix(output);
            self.clear_consumed_collection_slot_args(collection_slots, raw_aliases, args, output);
            variant_initializations.clear_result(output);
            seed_str_storage_layout(self.types, cells, raw_aliases, output);
            pending_reallocs.clear_result(output);
            return;
        }
        if let [name] = functions.as_slice() {
            self.check_direct_call(
                cells,
                collection_slots,
                raw_aliases,
                function_aliases,
                pending_reallocs,
                variant_initializations,
                output,
                &target(name),
                args,
                effect,
                span,
            );
            return;
        }

        // 一度の呼び出しで実行される関数は一つである。候補ごとに同じ入力から
        // 検査を始め、別の候補が初期化した領域を読み出しの根拠に使わない。
        let mut alternatives = alloc::vec::Vec::new();
        for name in functions {
            let mut state = ResourceCheckState::new(
                cells.clone(),
                collection_slots.clone(),
                raw_aliases.clone(),
                function_aliases.clone(),
                pending_reallocs.clone(),
                variant_initializations.clone(),
            );
            let paths = self.check_direct_call_paths(
                &mut state.cells,
                &mut state.collection_slots,
                &mut state.raw_aliases,
                &state.function_aliases,
                &mut state.pending_reallocs,
                &mut state.variant_initializations,
                output,
                &target(name),
                args,
                effect,
                span,
            );
            if let Some(paths) = paths {
                alternatives.extend(paths.into_iter().map(|(_, state)| state));
            } else {
                alternatives.push(state);
            }
        }
        merge_path_alternatives_into(
            &alternatives,
            cells,
            collection_slots,
            raw_aliases,
            function_aliases,
            pending_reallocs,
            variant_initializations,
        );
        self.path_alternatives =
            ResourcePathAlternatives::from_states_preserving_result_variants(alternatives, output);
    }
}

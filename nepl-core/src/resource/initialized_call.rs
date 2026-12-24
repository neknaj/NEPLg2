extern crate alloc;

use super::cell_state::CellTable;
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::collection_slot_storage_carrier::type_can_carry_collection_slot_storage;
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
use super::model::{CellState, EffectOp, Place, ResourceCallTarget};
use super::raw_realloc::PendingRawReallocs;
use super::report::ResourceCheckOperation;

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
        if !self.consume_args(cells, args, ResourceCheckOperation::CallArgument, span) {
            return None;
        }
        discard_call_arg_loaded_value_origins(cells, args);
        let external_inputs_available =
            self.ensure_external_io_initialized_inputs(cells, raw_aliases, effect, args, span);
        if !external_inputs_available {
            raw_aliases.clear(output);
            pending_reallocs.clear_result(output);
            variant_initializations.clear_result(output);
            return None;
        }
        cells.mark_initialized(output);
        self.apply_external_io_initialized_effect(cells, raw_aliases, effect, args);
        if !self.apply_call_return_raw_alias(raw_aliases, output, target, args) {
            raw_aliases.clear(output);
        } else {
            self.transfer_returned_storage(cells, raw_aliases, output, args);
        }
        apply_direct_call_i32_scalar_summary(
            raw_aliases,
            output,
            target,
            args,
            self.i32_scalar_summaries,
            self.types,
        );
        let release_requirements_ok = self.apply_call_raw_cell_initialization_summary(
            cells,
            raw_aliases,
            variant_initializations,
            output,
            target,
            args,
            span,
        );
        if !release_requirements_ok {
            raw_aliases.clear(output);
            pending_reallocs.clear_result(output);
            variant_initializations.clear_result(output);
        } else {
            record_direct_call_i32_facts(raw_aliases, target, output, args);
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

    /// 引数の所有者をそのまま返した場合、復帰後に参照できるのは戻り値の側である。
    /// 元の変数の移動記録を保ち、格納場所と初期化範囲を戻り値に引き継ぐ。
    fn transfer_returned_storage(
        &self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        output: &Place,
        args: &[Place],
    ) {
        if self.types.is_copy(output.ty) {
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
        raw_aliases.move_owner_aliases(&source, output);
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
            self.clear_consumed_collection_slot_args(collection_slots, raw_aliases, args);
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

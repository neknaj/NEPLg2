use super::cell_state::CellTable;
use super::collection_slot_state_table::CollectionSlotStateTable;
use super::function_alias::FunctionAliasTable;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_summary::RawCellInitializationFunctionSummary;
use super::initialized_summary_apply_param::apply_param_initialization_summary;
use super::initialized_summary_apply_return::apply_return_initialization_summary;
use super::initialized_variant::PendingVariantRawCellInitializations;
use super::model::{EffectOp, Place, ResourceCallTarget};

impl ResourceCheckEngine<'_> {
    pub(super) fn apply_call_raw_cell_initialization_summary(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &CollectionSlotStateTable,
        raw_aliases: &mut RawCellAddressAliases,
        function_aliases: &FunctionAliasTable,
        variant_initializations: &mut PendingVariantRawCellInitializations,
        output: &Place,
        target: &ResourceCallTarget,
        args: &[Place],
        effect: &EffectOp,
        span: crate::span::Span,
    ) -> bool {
        let ResourceCallTarget::User { name, type_args, .. } = target else {
            return true;
        };
        if let [input] = args {
            if let Some(arm) = self.raw_init_summaries.returning_arm(name) {
                let payload = super::variant_name::returns_bound_payload(arm);
                variant_initializations.apply_variant(
                    self.types,
                    cells,
                    raw_aliases,
                    input,
                    &arm.pattern,
                    payload.then_some(output),
                );
                if crate::resource_primitives::type_is_owner_token(self.types, output.ty)
                    && payload
                {
                    if let Some(source) =
                        super::place_utils::match_bind_payload_place(input, arm, output)
                    {
                        self.copy_raw_alias_and_rekey_cells(cells, raw_aliases, &source, output);
                    }
                }
            }
        }
        let reads = self.callback_read_summary(name, args, function_aliases);
        if let Some(summary) = reads.as_deref().or_else(|| self.raw_init_summaries.get(name)) {
            if !self.apply_raw_cell_initialization_function_summary(
                cells,
                collection_slots,
                raw_aliases,
                variant_initializations,
                output,
                args,
                type_args,
                effect,
                summary,
                span,
            ) {
                return false;
            }
        }
        // 呼び出しの要約は出力の以前の状態を消去する。復帰先のタグは
        // 読み出しと解放の必要条件をすべて検査した後に記録する。
        if super::initialized_summary_variant_type::return_type_may_have_variant_param_summary(
            self.types, output.ty,
        ) {
            if let Some(variant) = self.raw_init_summaries.returned_variant(
                self.types, name, output.ty, args, variant_initializations,
            ) {
                variant_initializations.record_returned_range_variant(output, variant);
            }
        }
        true
    }

    fn apply_raw_cell_initialization_function_summary(
        &mut self,
        cells: &mut CellTable,
        collection_slots: &CollectionSlotStateTable,
        raw_aliases: &mut RawCellAddressAliases,
        variant_initializations: &mut PendingVariantRawCellInitializations,
        output: &Place,
        args: &[Place],
        type_args: &[crate::types::TypeId],
        effect: &EffectOp,
        summary: &RawCellInitializationFunctionSummary,
        span: crate::span::Span,
    ) -> bool {
        let release_requirements_ok = self.apply_raw_cell_release_requirements(
            cells,
            collection_slots,
            raw_aliases,
            args,
            type_args,
            summary,
            span,
        );

        let callee = if summary.variant_param_byte_ranges.is_empty() {
            None
        } else {
            self.raw_init_summaries.read_inputs(&summary.function)
        };
        variant_initializations.record_call(
            self.types,
            raw_aliases,
            output,
            args,
            type_args,
            summary,
            callee,
        );

        let read_requirements_ok = variant_initializations.check_call_reads(
            self, cells, raw_aliases, output, args, type_args, summary, span,
        );

        // 読み出しには呼び出し前の値を使い、転送先を失効させた後に
        // 通常復帰したすべての経路で成立する書き込みを反映する。
        if release_requirements_ok && read_requirements_ok {
            variant_initializations.record_checked_bulk(
                self.types,
                cells,
                raw_aliases,
                output,
                args,
                summary,
                self.raw_init_summaries,
                effect,
            );
        }

        apply_return_initialization_summary(
            self.types,
            cells,
            raw_aliases,
            output,
            args,
            type_args,
            summary,
        );

        apply_param_initialization_summary(
            self.types,
            cells,
            raw_aliases,
            args,
            type_args,
            summary,
        );

        if release_requirements_ok && read_requirements_ok && summary.type_params.is_empty() {
            super::initialized_prefix_proof::apply_count_bounds(
                self.types, cells, raw_aliases, output, &summary.return_byte_ranges,
            );
        }
        release_requirements_ok && read_requirements_ok
    }
}

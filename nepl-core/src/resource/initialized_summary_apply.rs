use super::cell_state::CellTable;
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::initialized_summary::RawCellInitializationFunctionSummary;
use super::initialized_summary_apply_param::apply_param_initialization_summary;
use super::initialized_summary_apply_return::apply_return_initialization_summary;
use super::initialized_variant::PendingVariantRawCellInitializations;
use super::model::{Place, ResourceCallTarget};

impl ResourceCheckEngine<'_> {
    pub(super) fn apply_call_raw_cell_initialization_summary(
        &mut self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        variant_initializations: &mut PendingVariantRawCellInitializations,
        output: &Place,
        target: &ResourceCallTarget,
        args: &[Place],
        span: crate::span::Span,
    ) -> bool {
        let ResourceCallTarget::User { name, type_args } = target else {
            return true;
        };
        let Some(summary) = self.raw_init_summaries.get(name) else {
            return true;
        };
        self.apply_raw_cell_initialization_function_summary(
            cells,
            raw_aliases,
            variant_initializations,
            output,
            args,
            type_args,
            summary,
            span,
        )
    }

    fn apply_raw_cell_initialization_function_summary(
        &mut self,
        cells: &mut CellTable,
        raw_aliases: &mut RawCellAddressAliases,
        variant_initializations: &mut PendingVariantRawCellInitializations,
        output: &Place,
        args: &[Place],
        type_args: &[crate::types::TypeId],
        summary: &RawCellInitializationFunctionSummary,
        span: crate::span::Span,
    ) -> bool {
        let release_requirements_ok = self.apply_raw_cell_release_requirements(
            cells,
            raw_aliases,
            args,
            type_args,
            summary,
            span,
        );

        variant_initializations.record_call(
            self.types,
            raw_aliases,
            output,
            args,
            type_args,
            summary,
        );

        let read_requirements_ok = variant_initializations.check_call_reads(
            self, cells, raw_aliases, output, args, type_args, summary, span,
        );

        apply_return_initialization_summary(
            self.types,
            cells,
            raw_aliases,
            output,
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

        release_requirements_ok && read_requirements_ok
    }
}

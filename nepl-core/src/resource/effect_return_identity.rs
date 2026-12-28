use super::effect_check::ResourceEffectBoundaryEngine;
use super::effect_identity::{RawIdentitySource, RawIdentityTable};
use super::effect_region_input::may_return_region;
use super::effect_summary::{ParameterReturn, RawIdentityReturnProjection};
use super::function_alias::FunctionAliasTable;
use super::model::{Place, ResourceCallTarget};
use super::place_utils::place_with_checked_suffix;

impl ResourceEffectBoundaryEngine<'_> {
    pub(super) fn copy_call_return_identity(
        &self,
        identities: &mut RawIdentityTable,
        output: &Place,
        target: &ResourceCallTarget,
        args: &[Place],
    ) {
        if !self.propagate_return_provenance {
            return;
        }
        let ResourceCallTarget::User { name, .. } = target else {
            self.mark_unknown_region_result(identities, output);
            return;
        };
        let Some(summary) = self.summaries.get(name) else {
            self.mark_unknown_region_result(identities, output);
            return;
        };
        self.apply_internal_alloc_return_identities(
            identities,
            output,
            &summary.internal_alloc_returns,
        );
        for parameter_return in &summary.parameter_returns {
            self.copy_parameter_return_identity(identities, output, args, parameter_return);
        }
    }

    pub(super) fn copy_indirect_call_return_identity(
        &self,
        identities: &mut RawIdentityTable,
        function_aliases: &FunctionAliasTable,
        output: &Place,
        callee: &Place,
        args: &[Place],
    ) {
        if !self.propagate_return_provenance {
            return;
        }
        let functions = function_aliases.function_symbols(callee);
        if functions.is_empty() {
            for arg in args {
                identities.merge_identity(arg, output);
            }
            self.mark_unknown_region_result(identities, output);
            return;
        }
        for function in functions {
            if let Some(summary) = self.summaries.get(function) {
                self.apply_internal_alloc_return_identities(
                    identities,
                    output,
                    &summary.internal_alloc_returns,
                );
                for parameter_return in &summary.parameter_returns {
                    self.copy_parameter_return_identity(identities, output, args, parameter_return);
                }
            } else {
                self.mark_unknown_region_result(identities, output);
            }
        }
    }

    // 外部関数などの未証明の戻り値は合流の際にも明示的に残す。
    fn mark_unknown_region_result(&self, identities: &mut RawIdentityTable, output: &Place) {
        if self.track_alloc_identities && self.types.is_some_and(|t| may_return_region(t, output.ty)) {
            identities.mark_unproven(output);
        }
    }

    fn apply_internal_alloc_return_identities(
        &self,
        identities: &mut RawIdentityTable,
        output: &Place,
        returns: &[RawIdentityReturnProjection],
    ) {
        for returned in returns {
            let Some(target) =
                place_with_checked_suffix(self.types, output, &returned.projections, returned.ty)
            else {
                continue;
            };
            if returned.origins.iter().any(|origin| origin.source == RawIdentitySource::UnprovenRegion) {
                // 未証明の経路は合流点に記録する。他の経路の入力まで汚染しない。
                identities.mark_unproven(&target);
                for origin in &returned.origins {
                    if origin.source != RawIdentitySource::UnprovenRegion {
                        identities.mark_many(&target, core::slice::from_ref(origin));
                    }
                }
            } else {
                identities.mark_many(&target, &returned.origins);
            }
        }
    }

    fn copy_parameter_return_identity(
        &self,
        identities: &mut RawIdentityTable,
        output: &Place,
        args: &[Place],
        parameter_return: &ParameterReturn,
    ) {
        let Some((source, target)) = parameter_return.resolve(self.types, args, output) else {
            return;
        };
        identities.merge_identity(&source, &target);
    }
}

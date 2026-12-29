use alloc::collections::BTreeMap;
use alloc::format;
use alloc::vec::Vec;

use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::diagnostics::type_error;
use super::env::{Binding, BindingKind};
use super::generic_call_constraints::{
    resolve_generic_type_args_from_constraints, GenericCallConstraint,
};
use super::integer::integer_preference;
use super::model::EntryOrigin;
use super::overload_candidate::{
    CandidateTraitFailure, OverloadCandidate, OverloadCandidateRejection, OverloadCandidateStats,
};
use super::overload_diagnostic::CallSite;
use super::overload_narrowing::narrow_call_candidates;
use super::signature::function_signature_string;
use super::traits::insert_substitution_mapping;
use super::type_expectation::TypeExpectation;
use super::{BlockChecker, StackEntry};

macro_rules! overload_selection_log {
    ($($arg:tt)*) => {{
        #[cfg(target_os = "none")]
        {
            let _ = core::format_args!($($arg)*);
        }
        #[cfg(not(target_os = "none"))]
        {
            std::eprintln!($($arg)*);
        }
    }};
}

fn result_may_satisfy_expectation(
    ctx: &mut TypeCtx,
    declared_result: TypeId,
    expectation: TypeExpectation,
) -> bool {
    let expected = expectation.target();
    // This is only a pre-materialization filter. Rollback-scoped unification
    // accepts cases where the declared generic result and the outer expected
    // result contain unknowns in different positions, while preserving the
    // actual TypeCtx state for the real candidate check below.
    let checkpoint = ctx.checkpoint();
    let may_satisfy = ctx.unify(declared_result, expected).is_ok()
        || ctx.type_pattern_matches(declared_result, expected)
        || ctx.type_pattern_matches(expected, declared_result);
    ctx.rollback(checkpoint);
    may_satisfy
}

impl<'a> BlockChecker<'a> {
    pub(super) fn select_overload_candidate(
        &mut self,
        name: &str,
        bindings: &[Binding],
        args: &[StackEntry],
        explicit_type_args: &[TypeId],
        expected_ret: Option<TypeExpectation>,
        span: Span,
    ) -> Result<(Binding, Option<TypeExpectation>), EntryOrigin> {
        let use_expected = expected_ret.is_some() && bindings.len() > 1;
        if crate::log::is_verbose() && use_expected {
            if let Some(expectation) = expected_ret {
                overload_selection_log!(
                    "overload debug: '{}' using expected_ret={}",
                    name,
                    self.ctx.type_to_string(expectation.target())
                );
            }
        }

        let mut candidates = Vec::new();
        let mut first_generic_conflict = None;
        let mut stats = OverloadCandidateStats::default();
        for binding in bindings {
            stats.record_considered();
            if crate::log::is_verbose() {
                overload_selection_log!(
                    "overload debug: consider '{}' candidate {}",
                    name,
                    function_signature_string(self.ctx, binding.ty)
                );
            }
            let func_data = match self.ctx.get(binding.ty) {
                TypeKind::Function {
                    type_params,
                    params,
                    result,
                    effect,
                } => (type_params, params, result, effect),
                _ => {
                    if crate::log::is_verbose() {
                        overload_selection_log!(
                            "overload debug: skip '{}' candidate {} reason=not_function",
                            name,
                            function_signature_string(self.ctx, binding.ty)
                        );
                    }
                    stats.record_rejection(OverloadCandidateRejection::NotFunction);
                    continue;
                }
            };
            let (type_params, params, result, effect) = func_data;
            if !explicit_type_args.is_empty() && type_params.len() != explicit_type_args.len() {
                stats.record_rejection(OverloadCandidateRejection::TypeArgumentCount);
                continue;
            }
            let declared_user_param_count = params.len();
            if declared_user_param_count != args.len() {
                if crate::log::is_verbose() {
                    overload_selection_log!(
                        "overload debug: skip '{}' candidate {} reason=arity user_params={} args={}",
                        name,
                        function_signature_string(self.ctx, binding.ty),
                        declared_user_param_count,
                        args.len()
                    );
                }
                stats.record_rejection(OverloadCandidateRejection::UserArity);
                continue;
            }
            if use_expected && explicit_type_args.is_empty() {
                if let Some(expectation) = expected_ret {
                    if !result_may_satisfy_expectation(self.ctx, result, expectation) {
                        if crate::log::is_verbose() {
                            overload_selection_log!(
                                "overload debug: skip '{}' candidate {} reason=declared_expected_ret result={} expected={}",
                                name,
                                function_signature_string(self.ctx, binding.ty),
                                self.ctx.type_to_string(result),
                                self.ctx.type_to_string(expectation.target())
                            );
                        }
                        stats.record_rejection(OverloadCandidateRejection::DeclaredExpectedResult);
                        continue;
                    }
                }
            }

            let checkpoint = self.ctx.checkpoint();
            stats.record_materialized();
            let (inst_ty, instantiated_type_args, type_arg_mapping) = if !explicit_type_args
                .is_empty()
            {
                let mut mapping = BTreeMap::new();
                for (p, a) in type_params.iter().zip(explicit_type_args.iter()) {
                    insert_substitution_mapping(self.ctx, &mut mapping, *p, *a);
                }
                let substituted_params = params
                    .iter()
                    .map(|p| self.ctx.substitute(*p, &mapping))
                    .collect::<Vec<_>>();
                let substituted_result = self.ctx.substitute(result, &mapping);
                (
                    self.ctx
                        .function(Vec::new(), substituted_params, substituted_result, effect),
                    Vec::new(),
                    mapping,
                )
            } else {
                self.ctx.instantiate(binding.ty)
            };

            let func_ty = self.ctx.get(inst_ty);
            let (c_params, c_result, _c_effect) = match func_ty {
                TypeKind::Function {
                    params,
                    result,
                    effect,
                    ..
                } => (params, result, effect),
                _ => {
                    if crate::log::is_verbose() {
                        overload_selection_log!(
                            "overload debug: skip '{}' candidate {} reason=not_function_instantiated",
                            name,
                            function_signature_string(self.ctx, binding.ty)
                        );
                    }
                    stats.record_rejection(OverloadCandidateRejection::InstantiatedNotFunction);
                    self.ctx.rollback(checkpoint);
                    continue;
                }
            };
            let bounds = match &binding.kind {
                BindingKind::Func { type_param_bounds, .. }
                    if bindings.len() > 1 && !type_param_bounds.is_empty() =>
                {
                    Some(type_param_bounds)
                }
                _ => None,
            };
            let user_params = &c_params;
            let mut ok = true;
            let mut generic_constraints = Vec::new();
            let mut rejected_argument = None;
            if use_expected {
                if let Some(expectation) = expected_ret {
                    let constraint =
                        GenericCallConstraint::expected_result(result, c_result, expectation, span);
                    generic_constraints.push(constraint);
                    if let Err(_) = constraint.check(self.ctx) {
                        if crate::log::is_verbose() {
                            overload_selection_log!(
                                "overload debug: skip '{}' candidate {} reason=expected_ret result={} expected={}",
                                name,
                                function_signature_string(self.ctx, binding.ty),
                                self.ctx.type_to_string(c_result),
                                self.ctx.type_to_string(expectation.target())
                            );
                        }
                        stats.record_rejection(OverloadCandidateRejection::ExpectedResult);
                        ok = false;
                    }
                }
            }
            if ok {
                self.constrain_literal_parameters(args, user_params);
                for (idx, (arg, pty)) in args.iter().zip(user_params.iter()).enumerate() {
                    // 失敗した引数の部分的な単一化を、先行する引数の制約判定に使わない。
                    let before_arg = (bounds.is_some() && idx > 0 && candidates.is_empty())
                        .then(|| self.ctx.checkpoint());
                    let actual = match self.literal_context_type(arg, *pty) {
                        Some(Ok(resolved)) => Some(resolved),
                        Some(Err(_)) => {
                            if crate::log::is_verbose() {
                                overload_selection_log!(
                                    "overload debug: skip '{}' candidate {} reason=literal_context arg={} param={}",
                                    name,
                                    function_signature_string(self.ctx, binding.ty),
                                    self.ctx.type_to_string(arg.ty),
                                    self.ctx.type_to_string(*pty)
                                );
                            }
                            None
                        }
                        None => Some(arg.ty),
                    };
                    if let Some(actual) = actual {
                        let constraint = GenericCallConstraint::argument(
                            idx,
                            params[idx],
                            *pty,
                            actual,
                            arg.expr.span,
                        );
                        generic_constraints.push(constraint);
                        if constraint.check(self.ctx).is_ok() {
                            if let Some(snapshot) = before_arg {
                                self.ctx.commit(snapshot);
                            }
                            continue;
                        }
                        if crate::log::is_verbose() {
                            overload_selection_log!(
                                "overload debug: skip '{}' candidate {} reason=unify arg={} param={}",
                                name,
                                function_signature_string(self.ctx, binding.ty),
                                self.ctx.type_to_string(actual),
                                self.ctx.type_to_string(*pty)
                            );
                        }
                    }

                    // 先行引数だけで trait 制約に違反する候補は、当該引数を
                    // 訂正しても呼び出せない。型が未確定の制約は保留する。
                    let mut rejection = OverloadCandidateRejection::ArgumentType {
                        index: idx,
                        out_of_range: actual.is_none(),
                    };
                    if let (Some(snapshot), Some(bounds)) = (before_arg, bounds) {
                        self.ctx.rollback(snapshot);
                        if matches!(
                            self.check_candidate_trait_bounds(
                                binding.ty,
                                inst_ty,
                                bounds,
                                &type_arg_mapping,
                            ),
                            Err(CandidateTraitFailure::Unsatisfied { .. })
                        ) {
                            rejection = OverloadCandidateRejection::ArgumentAndBound;
                        }
                    }
                    if actual.is_some() && !type_params.is_empty() && explicit_type_args.is_empty() {
                        rejected_argument = GenericCallConstraint::complete_argument_evidence(
                            &mut generic_constraints, args, &params, user_params, idx,
                        );
                    }
                    stats.record_rejection(rejection);
                    ok = false;
                    break;
                }
            }
            if explicit_type_args.is_empty() {
                let resolution = resolve_generic_type_args_from_constraints(
                    self.ctx,
                    &type_params,
                    instantiated_type_args,
                    &generic_constraints,
                );
                // 後続引数に独立した矛盾があっても、棄却の原因になった引数を優先する。
                if let Some(conflict) = resolution.conflicts.into_iter().find(|conflict| {
                    rejected_argument.is_none_or(|arg| conflict.requirement(self.ctx, arg).is_some())
                }) {
                    if crate::log::is_verbose() {
                        overload_selection_log!(
                            "overload debug: skip '{}' candidate {} reason=generic_constraint_conflict message={}",
                            name,
                            function_signature_string(self.ctx, binding.ty),
                            conflict.diagnostic_message(self.ctx)
                        );
                    }
                    if first_generic_conflict.is_none() {
                        // The instantiated type ids belong to the candidate's checkpoint.
                        let error = type_error(
                            TypeDiagnosticCode::GenericConstraintConflict,
                            format!(
                                "in call to `{name}`, {}",
                                conflict.diagnostic_message(self.ctx)
                            ),
                            span,
                        );
                        first_generic_conflict = Some(conflict.label_arguments(
                            self.ctx, error, &generic_constraints,
                        ));
                    }
                    stats.record_rejection(OverloadCandidateRejection::GenericConstraintConflict);
                    ok = false;
                }
            }
            if let Some(type_param_bounds) = bounds.filter(|_| ok) {
                if let Err(reason) = self.check_candidate_trait_bounds(
                    binding.ty,
                    inst_ty,
                    type_param_bounds,
                    &type_arg_mapping,
                ) {
                    stats.record_trait_rejection(self.ctx, reason);
                    ok = false;
                }
            }
            if ok {
                if crate::log::is_verbose() {
                    overload_selection_log!(
                        "overload debug: accept '{}' candidate {}",
                        name,
                        function_signature_string(self.ctx, binding.ty)
                    );
                }
                stats.record_accepted();
                let rank = integer_preference(self.ctx, args, user_params);
                candidates.push((
                    OverloadCandidate::from_instantiation(self.ctx, binding, inst_ty, args.len()),
                    rank,
                ));
            }
            self.ctx.rollback(checkpoint);
        }
        stats.assert_materialization_guard();
        if crate::log::is_verbose() {
            overload_selection_log!(
                "overload debug: '{}' stats considered={} materialized={} accepted={} pre_materialized_rejected={}",
                name,
                stats.considered,
                stats.materialized,
                stats.accepted,
                stats.pre_materialized_rejections()
            );
        }

        if candidates.is_empty() {
            // ブロックの末尾では、引数だけで一意に決まる関数の結果型を
            // 呼び出し側で検査する。型注釈と通常の仮引数にはこの規則を適用しない。
            if expected_ret.is_some_and(TypeExpectation::is_block_result)
                && stats.rejected_only_by_result()
            {
                let mark = self.diagnostics.len();
                let selected = self.select_overload_candidate(
                    name,
                    bindings,
                    args,
                    explicit_type_args,
                    None,
                    span,
                );
                if selected.is_ok() {
                    return selected;
                }
                self.diagnostics.truncate(mark);
            }
            if crate::log::is_verbose() {
                let arg_tys = args
                    .iter()
                    .map(|a| self.ctx.type_to_string(a.ty))
                    .collect::<Vec<_>>()
                    .join(", ");
                let all = bindings
                    .iter()
                    .map(|b| format!("{}:{}", b.name, function_signature_string(self.ctx, b.ty)))
                    .collect::<Vec<_>>()
                    .join(" | ");
                overload_selection_log!(
                    "overload debug: no candidate for '{}' args=[{}] candidates=[{}]",
                    name,
                    arg_tys,
                    all
                );
            }
            let site = CallSite {
                ctx: self.ctx,
                name,
                span,
                args,
                expected: expected_ret,
            };
            self.diagnostics.push(site.no_match(
                bindings,
                explicit_type_args,
                &stats,
                first_generic_conflict,
            ));
            return Err(EntryOrigin::Implicit);
        }

        match narrow_call_candidates(self.ctx, self.current_effect, name, candidates) {
            Ok(candidate) => Ok((candidate.binding.clone(), expected_ret)),
            Err(ambiguity) => {
                if crate::log::is_verbose() {
                    overload_selection_log!(
                        "overload debug: '{}' {}",
                        name,
                        ambiguity.debug_description()
                    );
                }
                let site = CallSite {
                    ctx: self.ctx,
                    name,
                    span,
                    args,
                    expected: expected_ret,
                };
                self.diagnostics.push(site.ambiguous(&ambiguity));
                Err(site.ambiguity_origin(&ambiguity))
            }
        }
    }
}

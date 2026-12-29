use alloc::vec::Vec;

use crate::types::{TypeId, TypeKind};

use super::call_expectations::{CallSignature, PipeInput};
use super::type_expectation::TypeExpectation;
use super::{BlockChecker, StackEntry};

impl<'a> BlockChecker<'a> {
    /// A complete overloaded call may need the pipe target's first parameter
    /// to select its result. Determine its extent without resolving it first.
    pub(super) fn complete_overloaded_pipe_source(
        &self,
        stack: &[StackEntry],
        base: usize,
    ) -> bool {
        let Some(entry) = stack.get(base) else {
            return false;
        };
        if !self.is_unresolved_overloaded_callable_entry(entry) {
            return false;
        }
        entry.has_declared_arity(stack.len() - base - 1)
    }

    /// An incomplete outer call stays on the stack while its last argument
    /// passes through the pipe, as in `add 1 |> add 2 3`.
    pub(super) fn pipe_source_needs_more_args(&self, stack: &[StackEntry], base: usize) -> bool {
        let Some(entry) = stack.get(base) else {
            return false;
        };
        if !entry.auto_call {
            return false;
        }
        let TypeKind::Function { params, .. } = self.ctx.get(self.ctx.resolve_id(entry.ty)) else {
            return false;
        };
        params.len() > stack.len() - base - 1
    }

    fn pipe_target_input_type(
        &mut self,
        entry: &StackEntry,
        expected_result: Option<TypeId>,
    ) -> Option<TypeId> {
        if self.is_unresolved_overloaded_callable_entry(entry) {
            return self.next_parameter_type(entry, &[], expected_result);
        }
        let (params, result, effect) = self.function_signature_for_entry(entry)?;
        params.first()?;
        let ty = self.ctx.function(Vec::new(), params, result, effect);
        self.project_argument_type(&[CallSignature::Value(ty)], 0, expected_result, &[], None)
    }

    pub(super) fn reduce_pipe_pending_segment_with_target(
        &mut self,
        mut pending: Vec<StackEntry>,
        target: &StackEntry,
        fallback_expected: Option<TypeId>,
        final_target: bool,
        mut projected: Option<PipeInput>,
    ) -> Option<StackEntry> {
        if pending.is_empty() {
            return None;
        }
        // An intermediate target may return a wrapper such as Result<Vec<T>, E>
        // even when the chain returns Vec<T>. Only the final target is required
        // to produce the chain's result type.
        let target_result = fallback_expected.filter(|_| final_target);
        let mut expected_input = projected
            .as_ref()
            .and_then(|stage| stage.ty)
            .or_else(|| self.pipe_target_input_type(target, target_result));
        // パイプの左辺は右辺の第一引数である。左辺の実引数がそろった段階で、
        // 通常の前置式と同じ規則により両側の呼び出しの候補を照合する。
        if self.complete_overloaded_pipe_source(&pending, 0)
            && (self.is_unresolved_overloaded_callable_entry(target)
                || projected.as_ref().is_some_and(|stage| stage.constraints.is_some()))
            && pending[1..].iter().all(|entry| !self.stack_entry_is_open_call(entry))
            && expected_input.is_none_or(|ty| {
                super::hir_finalize::type_contains_unbound_var_outside(self.ctx, ty, &[])
            })
        {
            let (source, args) = pending.split_first_mut()?;
            expected_input = self.nested_result_expectation(
                core::slice::from_ref(target),
                0,
                target_result.map(|ty| TypeExpectation::outer_consumer_argument(ty, 0)),
                source,
                args,
                expected_input,
                projected.as_mut().and_then(|stage| stage.constraints.take()),
                projected.as_ref().is_none_or(|stage| stage.alternatives.is_empty()),
            )
            .or(expected_input);
        }
        let mut open_calls = Vec::new();
        for (i, entry) in pending.iter().enumerate() {
            let rty = self.ctx.resolve_id(entry.ty);
            if entry.auto_call && matches!(self.ctx.get(rty), TypeKind::Function { .. }) {
                open_calls.push(i);
            }
        }
        self.reduce_calls_from(
            &mut pending,
            &mut open_calls,
            0,
            expected_input.map(|t| TypeExpectation::outer_consumer_argument(t, 0)),
            &[],
            projected.as_ref().map_or(&[], |stage| stage.alternatives.as_slice()),
        );
        if pending.len() == 1 {
            pending.pop()
        } else {
            None
        }
    }

    pub(super) fn pipe_pending_base(
        &mut self,
        stack: &[StackEntry],
        open_calls: &[usize],
        default_base: usize,
    ) -> usize {
        if stack.len() <= default_base + 1
            || self.complete_overloaded_pipe_source(stack, default_base)
        {
            return default_base;
        }
        let top_idx = stack.len() - 1;
        let Some(_) = open_calls
            .iter()
            .rev()
            .copied()
            .find(|&idx| idx >= default_base && idx < top_idx)
        else {
            return default_base;
        };
        if self.pipe_segment_reduces_to_single_value(stack, default_base) {
            return default_base;
        }
        for idx in open_calls.iter().copied() {
            if idx < default_base || idx >= top_idx {
                continue;
            }
            if self.pipe_segment_reduces_to_single_value(stack, idx) {
                return idx;
            }
        }
        top_idx
    }

    pub(super) fn pipe_segment_reduces_to_single_value(
        &mut self,
        stack: &[StackEntry],
        segment_base: usize,
    ) -> bool {
        if segment_base >= stack.len() {
            return false;
        }
        let checkpoint = self.ctx.checkpoint();
        let diagnostics_len = self.diagnostics.len();
        let failed_calls_len = self.failed_call_results.len();
        let trait_checks_len = self.pending_trait_bound_checks.len();
        let mut segment = stack[segment_base..].to_vec();
        let mut open_calls = segment
            .iter()
            .enumerate()
            .filter_map(|(idx, entry)| {
                let rty = self.ctx.resolve_id(entry.ty);
                if entry.auto_call && matches!(self.ctx.get(rty), TypeKind::Function { .. }) {
                    Some(idx)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        self.reduce_calls(&mut segment, &mut open_calls, None);
        let reduced = segment.len() == 1 && self.failed_call_results.len() == failed_calls_len;
        self.failed_call_results.truncate(failed_calls_len);
        self.pending_trait_bound_checks.truncate(trait_checks_len);
        self.diagnostics.truncate(diagnostics_len);
        self.ctx.rollback(checkpoint);
        reduced
    }
}

//! Propagate constraints through a chain without choosing a declaration.
//!
//! An incomplete result such as `Result (Stack i32) .` already rules out a
//! producer of `Result (Vec .) .`. Only facts shared by the viable candidates
//! are passed upstream. Normal overload selection still checks each call.

mod argument_shape;

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{PrefixItem, Symbol};
use crate::types::{TypeId, TypeKind};

use super::env::{Binding, BindingKind};
use super::model::EntryOrigin;
use super::overload_candidate::CandidateTraitFailure;
use super::type_expectation::TypeExpectation;
use super::{BlockChecker, StackEntry};

/// 引数の期待型を求める間も、宣言された制約と呼び出し側の型引数を保持する。
/// 関数値には評価済みの型だけを使い、同名の宣言を再検索しない。
#[derive(Clone, Copy)]
pub(super) enum CallSignature<'a> {
    Declared(&'a Binding, &'a [TypeId]),
    Value(TypeId),
}

fn earlier_argument_types(args: &[StackEntry]) -> impl Iterator<Item = (usize, TypeId)> + '_ {
    args.iter()
        .enumerate()
        .filter(|(_, arg)| !matches!(arg.origin, EntryOrigin::CharLiteral))
        .map(|(i, arg)| (i, arg.ty))
}

impl BlockChecker<'_> {
    /// Return input types in reverse pipe order, ready for the forward sweep.
    /// The result of a stage constrains its input only through its signature.
    pub(super) fn pipe_input_types(
        &mut self,
        items: &[PrefixItem],
        mut expected: Option<TypeId>,
    ) -> Vec<Option<TypeId>> {
        let mut inputs = Vec::new();
        let mut end = items.len();
        for (pos, item) in items.iter().enumerate().rev() {
            if !matches!(item, PrefixItem::Pipe(_)) {
                continue;
            }
            expected = self.pipe_stage_input(&items[pos + 1..end], expected);
            inputs.push(expected);
            end = pos;
        }
        inputs
    }

    fn pipe_stage_input(
        &mut self,
        items: &[PrefixItem],
        expected: Option<TypeId>,
    ) -> Option<TypeId> {
        let (PrefixItem::Symbol(Symbol::Ident(id, type_args, false)), args) =
            items.split_first()?
        else {
            return None;
        };
        if !type_args.is_empty() {
            return None;
        }
        let lookup = self.lookup_callable_apply_bindings(&id.name, false, id.span);
        let signatures = if lookup.has_function_value_binding {
            vec![CallSignature::Value(
                self.lookup_unqualified_value_for_read(id, true)?.ty,
            )]
        } else {
            lookup
                .bindings
                .iter()
                .map(|binding| CallSignature::Declared(binding, &[]))
                .collect()
        };
        let mut known = Vec::new();
        let mut rest = args;
        let arity =
            self.collect_argument_types(&mut rest, 1..args.len() + 1, &signatures, &mut known);
        self.project_argument_type(&signatures, 0, expected, &known, arity)
    }

    /// `f (g x) y` と `f g x y` で、同じ呼び出しに属する y の型から g の
    /// 結果型を求める。各段の候補が引数の個数で一致するときだけ外側に進む。
    pub(super) fn following_argument_expectation(
        &mut self,
        stack: &[StackEntry],
        inner_pos: usize,
        min_func_pos: usize,
        expected: Option<TypeExpectation>,
        mut following: &[PrefixItem],
    ) -> Option<TypeId> {
        if following.is_empty() || matches!(following[0], PrefixItem::Pipe(_)) {
            return None;
        }
        let base = expected.map_or(min_func_pos, |e| min_func_pos.max(e.base_depth()));
        let mut end = inner_pos;
        let mut calls = Vec::new();
        let mut known = Vec::new();
        // 内側の呼び出しから順に、後続の各引数がどの呼び出しに属するかを求める。
        while let Some(pos) = self.pending_consumer(stack, end, base) {
            let entry = &stack[pos];
            let TypeKind::Function { params, .. } = self.ctx.get_ref(self.ctx.resolve_id(entry.ty))
            else {
                break;
            };
            let first = end - pos;
            if entry.assign.is_some()
                || first > params.len()
                || (!entry.type_args.is_empty() && entry.call_candidates().is_empty())
                || entry.call_candidates().iter().any(
                    |b| !matches!(b.kind, BindingKind::Func { arity, .. } if arity == params.len()),
                )
            {
                break;
            }
            let arity = params.len();
            calls.push((pos, end, known.len()));
            if first < arity
                && self.collect_argument_types(
                    &mut following,
                    first..arity,
                    &entry.call_signatures(),
                    &mut known,
                ) != Some(arity)
            {
                break;
            }
            end = pos;
            if following.is_empty() && expected.is_none() {
                break;
            }
        }
        if known.is_empty() {
            return None;
        }
        // 結果の期待型は外側から内側へ伝える。各段ではその呼び出しの引数だけを使う。
        let mut result = expected
            .filter(|e| {
                calls
                    .last()
                    .is_some_and(|&(pos, _, _)| pos == e.base_depth())
            })
            .map(|e| e.target());
        for (pos, end, start) in calls.into_iter().rev() {
            let earlier = &stack[pos + 1..end];
            known.extend(earlier_argument_types(earlier));
            result = self.project_argument_type(
                &stack[pos].call_signatures(),
                earlier.len(),
                result,
                &known[start..],
                None,
            );
            known.truncate(start);
        }
        result
    }

    /// In `f g h x` each open call consumes the value produced by the
    /// following one. Completed arguments before it refine the same signature.
    pub(super) fn prefix_chain_input(
        &mut self,
        stack: &[StackEntry],
        start: usize,
        end: usize,
        expected: TypeId,
    ) -> Option<TypeId> {
        let mut result = Some(expected);
        let mut pos = start;
        while pos < end {
            let entry = &stack[pos];
            if entry.assign.is_some() || !self.stack_entry_is_open_call(entry) {
                return None;
            }
            let next = (pos + 1..end)
                .find(|&i| self.stack_entry_is_open_call(&stack[i]))
                .unwrap_or(end);
            let previous = &stack[pos + 1..next];
            result = self.next_parameter_type(entry, previous, result);
            pos = next;
        }
        result
    }

    /// 先行する引数と結果型の両方に適合する定義に共通の仮引数型を求める。
    /// 文字リテラルは仮引数に応じて整数にもなるので、型が未指定の間は
    /// 候補を除外する根拠に使わない。次の引数の位置には含める。
    pub(super) fn next_parameter_type(
        &mut self,
        entry: &StackEntry,
        previous: &[StackEntry],
        expected: Option<TypeId>,
    ) -> Option<TypeId> {
        let signatures = entry.call_signatures();
        let known = earlier_argument_types(previous).collect::<Vec<_>>();
        self.project_argument_type(&signatures, previous.len(), expected, &known, None)
    }

    pub(super) fn project_argument_type(
        &mut self,
        signatures: &[CallSignature<'_>],
        index: usize,
        expected: Option<TypeId>,
        known: &[(usize, TypeId)],
        arity: Option<usize>,
    ) -> Option<TypeId> {
        self.project_call_type(signatures, Some(index), expected, known, arity)
    }

    /// index があるときは仮引数、ないときは結果の型を候補間で照合する。
    fn project_call_type(
        &mut self,
        signatures: &[CallSignature<'_>],
        index: Option<usize>,
        expected: Option<TypeId>,
        known: &[(usize, TypeId)],
        arity: Option<usize>,
    ) -> Option<TypeId> {
        let mut common = None;
        for &signature in signatures {
            let checkpoint = self.ctx.checkpoint();
            let (original, explicit, bounds) = match signature {
                CallSignature::Declared(binding, args) => {
                    let bounds = match &binding.kind {
                        BindingKind::Func {
                            type_param_bounds, ..
                        } => Some(type_param_bounds),
                        _ => None,
                    };
                    (binding.ty, args, bounds)
                }
                CallSignature::Value(ty) => (ty, &[][..], None),
            };
            let signature = self.independent_type(original);
            let (ty, fresh, mapping) = self.ctx.instantiate(signature);
            let TypeKind::Function { params, result, .. } = self.ctx.get(ty) else {
                self.ctx.rollback(checkpoint);
                continue;
            };
            if index.is_some_and(|i| i >= params.len())
                || arity.is_some_and(|arity| params.len() != arity)
            {
                self.ctx.rollback(checkpoint);
                continue;
            }
            let type_args_match = explicit.is_empty()
                || (fresh.len() == explicit.len()
                    && fresh.iter().zip(explicit).all(|(&var, &arg)| {
                        let arg = self.independent_type(arg);
                        self.ctx.unify(var, arg).is_ok()
                    }));
            let matches = type_args_match
                && expected.is_none_or(|expected| {
                    let target = self.independent_type(expected);
                    self.ctx.unify(result, target).is_ok()
                })
                && known.iter().all(|&(pos, actual)| {
                    let ty = self.independent_type(actual);
                    params
                        .get(pos)
                        .is_some_and(|&param| self.ctx.unify(param, ty).is_ok())
                });
            // 残る引数から型が決まる場合がある。制約違反が確定した候補だけを除く。
            if !matches
                || bounds.is_some_and(|bounds| {
                    matches!(
                        self.check_candidate_trait_bounds(original, ty, bounds, &mapping),
                        Err(CandidateTraitFailure::Unsatisfied { .. })
                    )
                })
            {
                self.ctx.rollback(checkpoint);
                continue;
            }
            let input = self.ctx.resolve_id(index.map_or(result, |i| params[i]));
            self.ctx.commit(checkpoint);
            common = Some(match common {
                None => input,
                Some(previous) => self.merge_expected_argument_type(previous, input)?,
            });
        }
        common.filter(|&ty| {
            !matches!(self.ctx.get(ty), TypeKind::Var(_)) || self.ctx.is_rigid_parameter(ty)
        })
    }

    /// Each candidate must see independent holes. In particular one choice
    /// of an error payload must not rule out another candidate.
    fn independent_type(&mut self, ty: TypeId) -> TypeId {
        let ty = self.ctx.resolve_id(ty);
        let mut mapping = BTreeMap::new();
        if !super::hir_finalize::type_contains_unbound_var_outside(self.ctx, ty, &[]) {
            return ty;
        }
        for (id, binding) in self.ctx.snapshot_type_var_bindings(ty) {
            if binding.is_some() || self.ctx.is_rigid_parameter(id) {
                continue;
            }
            if let TypeKind::Var(var) = self.ctx.get(id) {
                if var.label.is_none() {
                    let fresh = self.ctx.fresh_var(None);
                    self.ctx
                        .set_var_capabilities(fresh, var.copy_cap, var.clone_cap, var.drop_cap);
                    mapping.insert(id, fresh);
                }
            }
        }
        if mapping.is_empty() {
            ty
        } else {
            self.ctx.substitute(ty, &mapping)
        }
    }
}

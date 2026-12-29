//! Propagate constraints through a chain without choosing a declaration.
//!
//! An incomplete result such as `Result Stack i32 .` already rules out a
//! producer of `Result Vec . .`. Only facts shared by the viable candidates
//! are passed upstream. Normal overload selection still checks each call.

mod alternatives;
mod argument_shape;
mod effect_constraints;
mod name_role;

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{Effect, PrefixItem, Symbol};
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::env::{Binding, BindingKind};
use super::integer::{LiteralArgument, LiteralCheck};
use super::overload_narrowing::signature_effect;
use super::overload_candidate::CandidateTraitFailure;
use super::type_expectation::TypeExpectation;
use super::{BlockChecker, StackEntry};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum NameRole {
    Value,
    Call,
    Ambiguous,
    Limit,
}

/// 引数の期待型を求める間も、宣言された制約と呼び出し側の型引数を保持する。
/// 関数値には評価済みの型だけを使い、同名の宣言を再検索しない。
#[derive(Clone, Copy)]
pub(super) enum CallSignature<'a> {
    Declared(&'a Binding, &'a [TypeId]),
    Value(TypeId),
}

impl CallSignature<'_> {
    fn effect(self, ctx: &TypeCtx) -> Option<Effect> {
        let ty = match self {
            Self::Declared(binding, _) => binding.ty,
            Self::Value(ty) => ty,
        };
        signature_effect(ctx, ty)
    }
}

/// パイプまたは前置式の残りの呼び出しが受け取れる型と、その経路の effect。
#[derive(Clone, Copy)]
pub(super) struct ParameterAlternative {
    ty: TypeId,
    effect: Option<Effect>,
    consumer: Span,
}

fn combined_effect(a: Option<Effect>, b: Option<Effect>) -> Option<Effect> {
    match (a, b) {
        (Some(Effect::Impure), _) | (_, Some(Effect::Impure)) => Some(Effect::Impure),
        (Some(Effect::Pure), Some(Effect::Pure)) => Some(Effect::Pure),
        _ => None,
    }
}

/// 内側の結果を要求する呼び出しの制約。単一の期待型を求められない
/// 場合も、後続引数が除外した候補を再び選択しないように保持する。
pub(super) struct ConsumerConstraints {
    result: Option<TypeId>,
    results: Vec<ParameterAlternative>,
    known: Vec<(usize, TypeId)>,
    literals: Vec<LiteralArgument>,
    arity: Option<usize>,
}

/// パイプの右辺の引数を一度だけ調べ、左辺を簡約するときに再利用する。
pub(super) struct PipeInput {
    pub(super) ty: Option<TypeId>,
    pub(super) constraints: Option<ConsumerConstraints>,
    pub(super) alternatives: Vec<ParameterAlternative>,
}

/// 先に入力から得られる制約を集め、結果の期待型が分かってから各段を照合する。
struct PipeStage {
    span: Span,
    bindings: Vec<Binding>,
    value: Option<TypeId>,
    annotation: Option<TypeId>,
    input: Option<TypeId>,
    known: Vec<(usize, TypeId)>,
    literals: Vec<LiteralArgument>,
    arity: Option<usize>,
}

impl PipeStage {
    fn signatures(&self) -> Vec<CallSignature<'_>> {
        if let Some(ty) = self.value {
            vec![CallSignature::Value(ty)]
        } else {
            self.bindings.iter().map(|binding| CallSignature::Declared(binding, &[])).collect()
        }
    }
}

#[derive(Default)]
struct ProjectedArgument {
    ty: Option<TypeId>,
    literal: Option<LiteralArgument>,
}

impl ProjectedArgument {
    fn append_literal(&mut self, index: usize, literals: &mut Vec<LiteralArgument>) {
        if let Some(mut arg) = self.literal.take() {
            arg.index = index;
            literals.push(arg);
        }
    }
}

fn earlier_argument_types(args: &[StackEntry]) -> impl Iterator<Item = (usize, TypeId)> + '_ {
    args.iter()
        .enumerate()
        .filter(|(_, arg)| !arg.is_contextual_literal())
        .map(|(i, arg)| (i, arg.ty))
}

fn literal_arguments(args: &[StackEntry]) -> impl Iterator<Item = LiteralArgument> + '_ {
    args.iter().enumerate().filter_map(|(index, arg)| {
        if let (super::model::EntryOrigin::CharLiteral, crate::hir::HirExprKind::LiteralI32(value)) =
            (&arg.origin, &arg.expr.kind)
        {
            return Some(LiteralArgument::character(index, *value));
        }
        Some(LiteralArgument::integer(index, arg.integer_value()?, arg.expr.span))
    })
}

impl BlockChecker<'_> {
    /// 戻り値と仮引数が同じ未束縛の型変数なら、外側の型が決まるまでは
    /// 整数の必要幅と文字の上限を伝える。いずれも同じ型で表せる必要がある。
    fn forwarded_argument(
        &mut self,
        signatures: &[CallSignature<'_>],
        known: &[(usize, TypeId)],
        literals: &[LiteralArgument],
        arity: Option<usize>,
    ) -> ProjectedArgument {
        let &[signature] = signatures else {
            return ProjectedArgument::default();
        };
        let ty = match signature {
            CallSignature::Declared(binding, _) => binding.ty,
            CallSignature::Value(ty) => ty,
        };
        let TypeKind::Function { params, result, .. } = self.ctx.get_ref(self.ctx.resolve_id(ty)) else {
            return ProjectedArgument::default();
        };
        let result = self.ctx.resolve_id(*result);
        if known.is_empty() && literals.is_empty()
            || !matches!(self.ctx.get_ref(result), TypeKind::Var(_))
            || !params.iter().any(|&p| self.ctx.resolve_id(p) == result)
        {
            return ProjectedArgument::default();
        }
        let mark = self.ctx.checkpoint();
        let mut projected = ProjectedArgument::default();
        if let Some((params, result)) = self.projected_signature(signature, None, None, known, arity) {
            let result = self.ctx.resolve_id(result);
            if matches!(self.ctx.get_ref(result), TypeKind::Var(_)) && !self.ctx.is_rigid_parameter(result) {
                let mut shared = literals.iter().filter(|arg| {
                    params.get(arg.index).is_some_and(|&ty| self.ctx.resolve_id(ty) == result)
                });
                projected.literal = shared.next().cloned();
                if let Some(literal) = &mut projected.literal {
                    for other in shared {
                        literal.combine(other);
                    }
                    if let CallSignature::Declared(binding, explicit) = signature {
                        if matches!(&binding.kind, BindingKind::Func { type_param_bounds, .. }
                            if !type_param_bounds.is_empty())
                        {
                            literal.checks.push(Rc::new(LiteralCheck::Bounds {
                                declaration: binding.clone(),
                                explicit: explicit.to_vec(),
                                known: known.to_vec(),
                            }));
                        }
                    }
                }
            } else if !super::hir_finalize::type_contains_unbound_var_outside(self.ctx, result, &[]) {
                self.ctx.commit(mark);
                projected.ty = Some(result);
                return projected;
            }
        }
        self.ctx.rollback(mark);
        projected
    }

    /// Return input types in reverse pipe order, ready for the forward sweep.
    /// The result of a stage constrains its input only through its signature.
    pub(super) fn pipe_input_types(
        &mut self,
        items: &[PrefixItem],
        mut expected: Option<TypeId>,
    ) -> Vec<Option<PipeInput>> {
        let mut parts = items.split(|item| matches!(item, PrefixItem::Pipe(_)));
        let mut incoming = self.expression_argument(parts.next().unwrap_or_default());
        let mut stages = Vec::new();
        for part in parts {
            let (stage, output) = self.pipe_stage(part, incoming).unzip();
            incoming = output.flatten().unwrap_or_default();
            stages.push(stage);
        }
        let mut inputs = Vec::with_capacity(stages.len());
        for stage in stages.into_iter().rev() {
            let downstream = inputs.last().and_then(Option::as_ref)
                .map_or(&[][..], |stage: &PipeInput| stage.alternatives.as_slice());
            let input = stage.map(|stage| self.pipe_stage_input(stage, expected, downstream));
            expected = input.as_ref().and_then(|stage| stage.ty);
            inputs.push(input);
        }
        inputs
    }

    fn pipe_stage(
        &mut self,
        items: &[PrefixItem],
        mut incoming: ProjectedArgument,
    ) -> Option<(PipeStage, Option<ProjectedArgument>)> {
        let (count, annotation) = self.leading_ascriptions(items)?;
        let (PrefixItem::Symbol(Symbol::Ident(id, type_args, false)), args) =
            items[count..].split_first()?
        else {
            return None;
        };
        if !type_args.is_empty() {
            return None;
        }
        let lookup = self.lookup_callable_apply_bindings(&id.name, false, id.span);
        let value = if lookup.has_function_value_binding {
            Some(self.lookup_unqualified_value_for_read(id, true)?.ty)
        } else {
            None
        };
        let mut stage = PipeStage {
            span: id.span, bindings: lookup.bindings, value, annotation, input: incoming.ty,
            known: Vec::new(), literals: Vec::new(), arity: None,
        };
        let signatures = stage.signatures();
        let mut known = Vec::new();
        let mut literals = Vec::new();
        incoming.append_literal(0, &mut literals);
        let mut rest = args;
        let arity = self.collect_argument_types(
            &mut rest, 1..args.len() + 1, &signatures, &mut known, &mut literals, None,
        );
        let output = annotation.is_none().then(|| {
            let len = known.len();
            known.extend(incoming.ty.map(|ty| (0, ty)));
            let output = self.forwarded_argument(&signatures, &known, &literals, arity);
            known.truncate(len);
            output
        });
        stage.known = known;
        stage.literals = literals;
        stage.arity = arity;
        Some((stage, output))
    }

    fn pipe_stage_input(
        &mut self,
        stage: PipeStage,
        expected: Option<TypeId>,
        downstream: &[ParameterAlternative],
    ) -> PipeInput {
        let expected = stage.annotation.or(expected);
        let arity = stage.arity;
        let signatures = stage.signatures();
        let ty = self.consumer_input_type(
            &signatures, 0, stage.input, expected, &stage.known, &stage.literals, arity,
        );
        let alternatives = if ty.is_none_or(|ty| {
            super::hir_finalize::type_contains_unbound_var_outside(self.ctx, ty, &[])
        }) {
            let targets = if stage.annotation.is_some() { &[] } else { downstream };
            self.parameter_alternatives(
                &signatures, 0, expected, targets, &stage.known, &stage.literals, arity, stage.span,
            )
        } else {
            Vec::new()
        };
        let constraints = (signatures.len() > 1).then_some(ConsumerConstraints {
            result: expected,
            results: Vec::new(),
            known: stage.known,
            literals: stage.literals,
            arity,
        });
        PipeInput { ty, constraints, alternatives }
    }

    /// `f g x y` で後続引数 y の型から `g x` の結果型を求める。
    /// 引数の個数が各段で一致する間は順に先読みする。異なる場合は
    /// 未完了の呼び出しと後続の式を併せて、型と区切りを照合する。
    pub(super) fn following_argument_expectation(
        &mut self,
        stack: &[StackEntry],
        inner_pos: usize,
        min_func_pos: usize,
        expected: Option<TypeExpectation>,
        following: &[PrefixItem],
        current: Option<LiteralArgument>,
    ) -> Option<TypeId> {
        self.argument_constraints(stack, inner_pos, min_func_pos, expected, following, current).0
    }

    pub(super) fn following_argument_constraints(
        &mut self,
        stack: &[StackEntry],
        inner_pos: usize,
        min_func_pos: usize,
        expected: Option<TypeExpectation>,
        following: &[PrefixItem],
    ) -> (Option<TypeId>, Option<ConsumerConstraints>) {
        self.argument_constraints(stack, inner_pos, min_func_pos, expected, following, None)
    }

    fn argument_constraints(
        &mut self,
        stack: &[StackEntry],
        inner_pos: usize,
        min_func_pos: usize,
        expected: Option<TypeExpectation>,
        mut following: &[PrefixItem],
        current: Option<LiteralArgument>,
    ) -> (Option<TypeId>, Option<ConsumerConstraints>) {
        let original = following;
        let at_end = matches!(following.first(), None | Some(PrefixItem::Pipe(_)));
        let base = expected.map_or(min_func_pos, |e| min_func_pos.max(e.base_depth()));
        // 引数の型注釈は、その内側の式が完成するまで外側の簡約を保留する。
        // 式の終端を決めるときは、注釈の手前にある呼び出しにも引数を残す。
        let operand_base = if expected.is_some_and(TypeExpectation::ends_before_pipe) {
            0
        } else {
            base
        };
        let mut end = inner_pos;
        let mut calls = Vec::new();
        let mut known = Vec::new();
        let mut literals = Vec::new();
        let mut incoming = ProjectedArgument { ty: None, literal: current };
        if incoming.literal.is_none() && inner_pos < stack.len() {
            let args = &stack[inner_pos + 1..];
            // 式末でも、同じ型変数を共有する字面は外側の候補で照合する。
            if !args.is_empty() && (!at_end || args.iter().any(StackEntry::is_contextual_literal)) {
                incoming = self.forwarded_argument(
                    &stack[inner_pos].call_signatures(),
                    &earlier_argument_types(args).collect::<Vec<_>>(),
                    &literal_arguments(args).collect::<Vec<_>>(),
                    Some(args.len()),
                );
            }
        }
        // 内側の呼び出しから順に、後続の各引数がどの呼び出しに属するかを求める。
        while let Some(pos) = self.pending_consumer(stack, end, operand_base) {
            let entry = &stack[pos];
            let TypeKind::Function { params, .. } = self.ctx.get_ref(self.ctx.resolve_id(entry.ty))
            else {
                break;
            };
            let arity = params.len();
            if entry.call_candidates().iter().any(
                |b| matches!(b.kind, BindingKind::Func { arity: n, .. } if n != arity),
            ) {
                let ty = self.pending_argument_type(stack, inner_pos, operand_base, expected, original);
                return (ty, None);
            }
            if pos < base {
                end = pos;
                continue;
            }
            let first = end - pos;
            if first > arity || (!entry.type_args.is_empty() && entry.call_candidates().is_empty()) {
                break;
            }
            // 式末でも外側の候補に引数の個数の違いがあれば、残数 0 が制約となる。
            if at_end && incoming.literal.is_none() {
                end = pos;
                continue;
            }
            let (start, literal_start) = (known.len(), literals.len());
            calls.push((pos, end, start, literal_start, incoming.ty));
            let signatures = entry.call_signatures();
            let earlier = &stack[pos + 1..end];
            known.extend(earlier_argument_types(earlier));
            literals.extend(literal_arguments(earlier));
            incoming.append_literal(earlier.len(), &mut literals);
            if first < arity
                && self.collect_argument_types(
                    &mut following,
                    first..arity,
                    &signatures,
                    &mut known,
                    &mut literals,
                    Some((&stack[..pos], operand_base)),
                ) != Some(arity)
            {
                break;
            }
            let len = known.len();
            known.extend(incoming.ty.map(|ty| (earlier.len(), ty)));
            incoming = self.forwarded_argument(
                &signatures, &known[start..], &literals[literal_start..], Some(arity),
            );
            known.truncate(len);
            end = pos;
        }
        // 後続引数の型が未確定でも、外側の関数の仮引数が結果型を指定し得る。
        if known.is_empty() && literals.is_empty() && calls.len() < 2 {
            return (None, None);
        }
        // 結果の期待型は外側から内側へ伝える。各段ではその呼び出しの引数だけを使う。
        let mut result = expected
            .filter(|e| {
                calls
                    .last()
                    .is_some_and(|&(pos, ..)| pos == e.base_depth())
            })
            .map(|e| e.target());
        let mut results = Vec::new();
        for (pos, end, start, literal_start, inferred) in calls.into_iter().rev() {
            let earlier = &stack[pos + 1..end];
            let signatures = stack[pos].call_signatures();
            let input = self.consumer_input_type(
                &signatures,
                earlier.len(),
                inferred,
                result,
                &known[start..],
                &literals[literal_start..],
                None,
            );
            if end == inner_pos {
                debug_assert_eq!(start, 0);
                return (input, Some(ConsumerConstraints {
                    result, results, known, literals, arity: None,
                }));
            }
            // 外側の別の引数に文字がある場合、単一の期待型に絞れなくても、
            // 各候補の入力型を次の呼び出しに対する結果型の制約として残す。
            let local = &literals[literal_start..];
            results = if (!results.is_empty() || local.iter().any(|arg| arg.character.is_some()))
                && input.is_none_or(|ty| {
                    super::hir_finalize::type_contains_unbound_var_outside(self.ctx, ty, &[])
                })
            {
                self.parameter_alternatives(
                    &signatures, earlier.len(), result, &results, &known[start..], local, None,
                    stack[pos].expr.span,
                )
            } else {
                Vec::new()
            };
            result = input;
            known.truncate(start);
            literals.truncate(literal_start);
        }
        (result, None)
    }

    /// In `f g h x` each open call consumes the value produced by the
    /// following one. Completed arguments before it refine the same signature.
    pub(super) fn prefix_chain_input(
        &mut self,
        stack: &[StackEntry],
        start: usize,
        end: usize,
        expected: Option<TypeId>,
    ) -> Option<TypeId> {
        let mut result = expected;
        let mut pos = start;
        // let は束縛先をスタックに残す。右辺の制約は最初の呼び出しから伝え、
        // let 自体の結果である unit を初期値の型には使わない。
        if pos < end && stack[pos].assign == Some(super::AssignKind::Let) {
            pos += 1;
            result = None;
        }
        while pos < end {
            let entry = &stack[pos];
            if !self.stack_entry_is_open_call(entry) {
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
    /// 未注釈の文字は仮の型で固定せず、各仮引数の型でその値を表せるか調べる。
    pub(super) fn next_parameter_type(
        &mut self,
        entry: &StackEntry,
        previous: &[StackEntry],
        expected: Option<TypeId>,
    ) -> Option<TypeId> {
        let signatures = entry.call_signatures();
        let known = earlier_argument_types(previous).collect::<Vec<_>>();
        let literals = literal_arguments(previous).collect::<Vec<_>>();
        self.consumer_input_type(&signatures, previous.len(), None, expected, &known, &literals, None)
    }

    /// 後続引数の先読みが期待型と矛盾する場合、検査済みの引数と期待型を優先する。
    /// それでも仮引数の型が定まらなければ、引数だけで型を求めて結果の不一致を診断する。
    /// 関数自体の選択には引き続き結果型を含む全制約を用いる。
    fn consumer_input_type(
        &mut self,
        signatures: &[CallSignature<'_>],
        index: usize,
        inferred: Option<TypeId>,
        expected: Option<TypeId>,
        known: &[(usize, TypeId)],
        literals: &[LiteralArgument],
        arity: Option<usize>,
    ) -> Option<TypeId> {
        let viable = self.complete_literal_candidates(signatures, index, expected, known, literals, arity);
        let signatures = viable.as_deref().unwrap_or(signatures);
        let projected = self.project_call_type(
            signatures, Some(index), inferred, expected, known, literals, arity,
        );
        if projected.is_some() || expected.is_none() {
            return projected;
        }
        if known.iter().any(|&(pos, _)| pos > index) {
            let earlier = known
                .iter()
                .copied()
                .filter(|&(pos, _)| pos < index)
                .collect::<Vec<_>>();
            if let Some(ty) = self.project_argument_type(signatures, index, expected, &earlier, arity) {
                return Some(ty);
            }
        }
        self.project_argument_type(signatures, index, None, known, arity)
    }

    /// 関数自体と関数の適用結果のどちらを引数にするかは、
    /// 各定義が実際に受け取れる関数型に従う。共通部分だけでは、
    /// どの定義にも渡せない関数が適合する場合がある。
    pub(super) fn function_argument_targets(
        &mut self,
        stack: &[StackEntry],
        expected: Option<TypeId>,
    ) -> Vec<TypeId> {
        let Some(target) = expected.filter(|&ty| {
            matches!(self.ctx.get_ref(self.ctx.resolve_id(ty)), TypeKind::Function { .. })
        }) else {
            return Vec::new();
        };
        if super::hir_finalize::type_contains_unbound_var_outside(self.ctx, target, &[]) {
            if let Some(pos) = self.pending_consumer(stack, stack.len(), 0)
                .filter(|&pos| self.is_unresolved_overloaded_callable_entry(&stack[pos]))
            {
                let previous = &stack[pos + 1..];
                let mut known = earlier_argument_types(previous).collect::<Vec<_>>();
                known.push((previous.len(), target));
                let alternatives = stack[pos].call_signatures().into_iter()
                    .filter_map(|signature| {
                        self.project_argument_type(&[signature], previous.len(), None, &known, None)
                    })
                    .collect::<Vec<_>>();
                if !alternatives.is_empty() {
                    return alternatives;
                }
            }
        }
        vec![target]
    }

    fn consumer_constraints(
        &mut self,
        stack: &[StackEntry],
        pos: usize,
        base: usize,
        expected: Option<TypeExpectation>,
    ) -> ConsumerConstraints {
        let start = expected.map_or(base, |e| e.base_depth());
        let result = if start >= base && start < pos {
            self.prefix_chain_input(stack, start, pos, expected.map(|e| e.target()))
        } else {
            expected.filter(|e| e.base_depth() == pos).map(|e| e.target())
        };
        ConsumerConstraints {
            result,
            results: Vec::new(),
            known: earlier_argument_types(&stack[pos + 1..]).collect(),
            literals: literal_arguments(&stack[pos + 1..]).collect(),
            arity: None,
        }
    }

    /// 無名関数の effect だけが未確定でも、仮引数と結果型の制約は維持する。
    /// 関数値を渡す場合と明示の関数型がある場合は、元の effect をそのまま使う。
    pub(super) fn lambda_effect_target(
        &mut self,
        stack: &[StackEntry],
        base: usize,
        expected: Option<TypeExpectation>,
        following: &[PrefixItem],
        parameter_count: usize,
    ) -> Option<TypeId> {
        let pos = self.pending_consumer(stack, stack.len(), base)?;
        let outer = &stack[pos];
        if !self.is_unresolved_overloaded_callable_entry(outer) {
            return None;
        }
        let context = if following.is_empty() {
            None
        } else {
            self.following_argument_constraints(stack, stack.len(), base, expected, following).1
        };
        let constraints = context.unwrap_or_else(|| {
            self.consumer_constraints(stack, pos, base, expected)
        });
        let index = stack.len() - pos - 1;
        let mut common = None;
        let mut pure = false;
        let mut impure = false;
        for signature in outer.call_signatures() {
            let Some((params, _)) = self.projected_signature(
                signature, Some(index), constraints.result, &constraints.known, constraints.arity,
            ) else {
                continue;
            };
            let TypeKind::Function { type_params, params, result, effect } =
                self.ctx.get(self.ctx.resolve_id(params[index]))
            else {
                return None;
            };
            if !type_params.is_empty() || params.len() != parameter_count {
                continue;
            }
            match effect {
                Effect::Pure => pure = true,
                Effect::Impure => impure = true,
            }
            // この段階では関数本体が要求する最小の effect を仮定する。
            // 内部の関数型は通常の期待型と同じ規則で照合する。
            let input = self.ctx.function(Vec::new(), params, result, Effect::Pure);
            common = Some(match common {
                None => input,
                Some(other) => self.merge_expected_argument_type(other, input)?,
            });
        }
        common.filter(|_| pure && impure)
    }

    /// `outer inner x` では、`outer` の仮引数型の共通部分が空でも、
    /// `inner x` の結果を受け取れる定義が一つに定まる場合がある。
    /// 各組を独立に照合し、適合する組の制約だけを内側の呼び出しに渡す。
    pub(super) fn nested_result_expectation(
        &mut self,
        stack: &[StackEntry],
        min_func_pos: usize,
        expected: Option<TypeExpectation>,
        inner: &mut StackEntry,
        args: &[StackEntry],
        hint: Option<TypeId>,
        context: Option<ConsumerConstraints>,
        complete_pipe: bool,
    ) -> Option<TypeId> {
        let pos = self.pending_consumer(stack, stack.len(), min_func_pos)?;
        let outer = &stack[pos];
        if !self.is_unresolved_overloaded_callable_entry(outer)
            && !context.as_ref().is_some_and(|c| {
                !c.results.is_empty() || c.literals.iter().any(|arg| arg.character.is_some())
            })
            && !stack[pos + 1..].iter().any(|arg| matches!(arg.origin, super::model::EntryOrigin::CharLiteral))
        {
            return None;
        }
        let index = stack.len() - pos - 1;
        let ConsumerConstraints { result, results, mut known, literals, arity } = context
            .unwrap_or_else(|| self.consumer_constraints(stack, pos, min_func_pos, expected));
        if let Some(ty) = hint {
            known.push((index, ty));
        }
        let targets = self.parameter_alternatives(
            &outer.call_signatures(), index, result, &results, &known, &literals, arity, outer.expr.span,
        );
        // 外側にも未解決の候補があれば、全経路を照合するまで effect の選択を保留する。
        let complete = complete_pipe && !stack[min_func_pos..pos].iter().any(|entry| {
            self.is_unresolved_overloaded_callable_entry(entry)
        });
        self.match_producer_targets(inner, args, &targets, complete)
    }

    pub(super) fn project_argument_type(
        &mut self,
        signatures: &[CallSignature<'_>],
        index: usize,
        expected: Option<TypeId>,
        known: &[(usize, TypeId)],
        arity: Option<usize>,
    ) -> Option<TypeId> {
        self.project_call_type(signatures, Some(index), None, expected, known, &[], arity)
    }

    /// 引数に適合する候補がすべて関数を返すとき、残りの引数はその関数に属する。
    /// 通常のスカラー演算では候補の具体化を省く。
    pub(super) fn produces_function(
        &mut self,
        entry: &StackEntry,
        result: TypeId,
        args: &[StackEntry],
    ) -> bool {
        if !self.is_unresolved_overloaded_callable_entry(entry) {
            return matches!(
                self.ctx.get_ref(self.ctx.resolve_id(result)),
                TypeKind::Function { .. }
            );
        }
        if !entry.call_candidates().iter().any(|binding| {
            matches!(
                self.ctx.get_ref(self.ctx.resolve_id(binding.ty)),
                TypeKind::Function { result, .. }
                    if matches!(self.ctx.get_ref(self.ctx.resolve_id(*result)),
                        TypeKind::Function { .. })
            )
        }) {
            return false;
        }
        let known = earlier_argument_types(args).collect::<Vec<_>>();
        self.project_call_type(&entry.call_signatures(), None, None, None, &known, &[], Some(args.len()))
            .is_some_and(|ty| matches!(
                self.ctx.get_ref(self.ctx.resolve_id(ty)),
                TypeKind::Function { .. }
            ))
    }

    /// index があるときは仮引数、ないときは結果の型を候補間で照合する。
    fn project_call_type(
        &mut self,
        signatures: &[CallSignature<'_>],
        index: Option<usize>,
        inferred: Option<TypeId>,
        expected: Option<TypeId>,
        known: &[(usize, TypeId)],
        literals: &[LiteralArgument],
        arity: Option<usize>,
    ) -> Option<TypeId> {
        let mut common = None;
        for &signature in signatures {
            let Some((params, result)) =
                self.projected_signature(signature, index, expected, known, arity)
            else {
                continue;
            };
            // 唯一の署名では、範囲外の字面にも仮引数型を伝えてその位置で診断する。
            if !self.literal_arguments_fit(literals, &params)
                && (signatures.len() != 1 || index.is_none()
                    || literals.iter().any(|arg| arg.index >= params.len()))
            {
                continue;
            }
            let input = self.ctx.resolve_id(index.map_or(result, |i| params[i]));
            // 内側の呼び出しから仮に得た型は、同じ型変数を共有する整数の
            // 既定幅を補う。結果の期待型や他の実引数による束縛を優先する。
            let input = inferred.filter(|_| {
                matches!(self.ctx.get_ref(input), TypeKind::Var(_))
                    && !self.ctx.is_rigid_parameter(input)
                    && literals.iter().any(|arg| self.ctx.resolve_id(params[arg.index]) == input)
            }).unwrap_or_else(|| self.projected_integer_type(input, literals, &params));
            common = Some(match common {
                None => input,
                Some(previous) => self.merge_expected_argument_type(previous, input)?,
            });
        }
        common.filter(|&ty| {
            !matches!(self.ctx.get(ty), TypeKind::Var(_)) || self.ctx.is_rigid_parameter(ty)
        })
    }

    /// 呼び出しの可否と、具体化した仮引数型および結果型を取得する。
    /// 引数の境界判定と、単一の期待型を求める処理で同じ制約を使う。
    pub(super) fn projected_signature(
        &mut self,
        signature: CallSignature<'_>,
        index: Option<usize>,
        expected: Option<TypeId>,
        known: &[(usize, TypeId)],
        arity: Option<usize>,
    ) -> Option<(Vec<TypeId>, TypeId)> {
        self.projected_signature_with_literals(signature, index, expected, known, arity, &[])
    }

    /// 具体型の引数と期待型を先に照合し、リテラルを残った型変数に照合する。
    /// trait の成否は、引数から決まる型変数をすべて具体化した時点で判定する。
    fn projected_signature_with_literals(
        &mut self,
        signature: CallSignature<'_>,
        index: Option<usize>,
        expected: Option<TypeId>,
        known: &[(usize, TypeId)],
        arity: Option<usize>,
        args: &[StackEntry],
    ) -> Option<(Vec<TypeId>, TypeId)> {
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
            return None;
        };
        if index.is_some_and(|i| i >= params.len())
            || arity.is_some_and(|arity| params.len() != arity)
        {
            self.ctx.rollback(checkpoint);
            return None;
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
        if matches {
            self.constrain_literal_parameters(args, &params);
        }
        let matches = matches && args.iter().zip(&params).all(|(arg, &parameter)| {
            if !arg.is_contextual_literal() {
                return true;
            }
            let actual = match self.literal_context_type(arg, parameter) {
                Some(Ok(ty)) => ty,
                Some(Err(_)) => return false,
                None => arg.ty,
            };
            self.ctx.unify(actual, parameter).is_ok()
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
            return None;
        }
        self.ctx.commit(checkpoint);
        Some((params, result))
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

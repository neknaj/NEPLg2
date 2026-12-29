//! 呼び出しの結果型が複数の候補を持つときの、仮引数型の射影。
//! 同じ型を受け取る候補も、外側の呼び出しの effect が異なる間は区別する。

use alloc::format;
use alloc::vec::Vec;

use crate::diagnostic::{type_display::type_name, Diagnostic};
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::span::Span;
use crate::typecheck::diagnostics::type_error;

use super::{
    combined_effect, earlier_argument_types, literal_arguments, BlockChecker, CallSignature, ConsumerConstraints,
    Effect, LiteralArgument, ParameterAlternative, StackEntry, TypeExpectation, TypeId, TypeKind,
};
use crate::typecheck::model::{AssignKind, EntryOrigin};

impl BlockChecker<'_> {
    /// 共通の型がなくても、宣言ごとの仮引数の型は内側の候補を制限できる。
    /// 空の列は追加の制約がないことを示す。無制約の型変数を受け取れる宣言が
    /// 一つでもあれば、その宣言が他の型も受け取れる可能性を残す。
    pub(super) fn parameter_alternatives(
        &mut self,
        signatures: &[CallSignature<'_>],
        index: usize,
        result: Option<TypeId>,
        alternatives: &[ParameterAlternative],
        known: &[(usize, TypeId)],
        literals: &[LiteralArgument],
        arity: Option<usize>,
        span: Span,
    ) -> Vec<ParameterAlternative> {
        let has_character = literals.iter().any(|arg| arg.character.is_some());
        if alternatives.is_empty() && signatures.len() < 2 && !has_character {
            return Vec::new();
        }
        let mut inputs = Vec::<ParameterAlternative>::new();
        let targets = alternatives
            .iter()
            .map(|target| (Some(target.ty), target.effect, target.consumer))
            .chain(alternatives.is_empty().then_some((result, Some(Effect::Pure), span)));
        for (target, downstream, origin) in targets {
            // 総称関数を経由しても、最も近い候補の分岐点を診断に使う。
            let consumer = if signatures.len() > 1 { span } else { origin };
            for &signature in signatures {
                let Some((params, _)) =
                    self.projected_signature(signature, Some(index), target, known, arity)
                else {
                    continue;
                };
                if !self.literal_arguments_fit(literals, &params) {
                    continue;
                }
                let input = self.ctx.resolve_id(params[index]);
                let effect = if params.iter().enumerate().all(|(pos, _)| {
                    pos == index || known.iter().any(|&(i, _)| i == pos)
                        || literals.iter().any(|arg| arg.index == pos)
                }) {
                    combined_effect(signature.effect(self.ctx), downstream)
                } else {
                    None
                };
                let mut add = |ctx: &crate::types::TypeCtx, ty, consumer| {
                    if !inputs.iter().any(|other| other.effect == effect && ctx.same_type(other.ty, ty)) {
                        inputs.push(ParameterAlternative { ty, effect, consumer });
                    }
                };
                if !matches!(self.ctx.get_ref(input), TypeKind::Var(_))
                    || self.ctx.is_rigid_parameter(input)
                {
                    add(self.ctx, input, consumer);
                    continue;
                }
                // 同じ型変数を使う別の引数に文字があるときは、その文字を
                // 表せる型だけを許す。無関係の型変数や整数の既定幅は拘束しない。
                let shared = |arg: &LiteralArgument| self.ctx.resolve_id(params[arg.index]) == input;
                let peer = literals.iter().find_map(|arg| {
                    (arg.index != index && shared(arg)).then(|| arg.result_span()).flatten()
                });
                if !literals.iter().any(|arg| arg.character.is_some() && shared(arg))
                    || peer.is_none() && literals.iter().any(|arg| arg.index == index)
                {
                    return Vec::new();
                }
                let mut with_input = known.to_vec();
                for ty in [self.ctx.char(), self.ctx.i32(), self.ctx.u8()] {
                    let mark = self.ctx.checkpoint();
                    with_input.push((index, ty));
                    let accepted = self.projected_signature(signature, Some(index), target, &with_input, arity)
                        .is_some_and(|(params, _)| self.literal_arguments_fit(literals, &params));
                    self.ctx.rollback(mark);
                    with_input.pop();
                    if accepted {
                        add(self.ctx, ty, peer.unwrap_or(consumer));
                    }
                }
            }
        }
        inputs
    }

    /// パイプの右辺と未完了の前置式を、内側の結果に対する一連の制約として扱う。
    /// 既に選択できた呼び出しは再検査せず、各段の検査済みの引数だけを照合する。
    pub(in crate::typecheck) fn constrain_by_alternatives(
        &mut self,
        stack: &[StackEntry],
        base: usize,
        expected: Option<TypeExpectation>,
        pipe: &[ParameterAlternative],
        hint: Option<TypeId>,
        producer: &mut StackEntry,
        args: &[StackEntry],
        character: Option<Span>,
        context: Option<&ConsumerConstraints>,
    ) -> Option<Result<TypeId, (Diagnostic, EntryOrigin)>> {
        let mut pos = expected.map_or(base, |e| base.max(e.base_depth()));
        if pipe.is_empty() && character.is_none() {
            // 直上の呼び出しだけの制約は nested_result_expectation が検査した。
            let immediate = self.pending_consumer(stack, stack.len(), pos)?;
            // 単一の総称宣言でも、先行する文字と同じ型変数を使う場合は
            // その文字を表現できる型の集合を途中の呼び出しまで伝える。
            if !stack[pos..immediate].iter().any(|e| {
                self.is_unresolved_overloaded_callable_entry(e)
                    || matches!(e.origin, EntryOrigin::CharLiteral)
            }) {
                return None;
            }
        }
        let mut inputs = pipe.to_vec();
        let mut result = expected
            .filter(|e| e.base_depth() == pos)
            .map(|e| e.target());
        if let Some(entry) = stack.get(pos) {
            if entry.assign == Some(AssignKind::Let)
                || !pipe.is_empty() && entry.assign == Some(AssignKind::Set)
            {
                pos += 1;
                result = None;
            }
        }
        while pos < stack.len() {
            let entry = &stack[pos];
            if !self.stack_entry_is_open_call(entry) {
                return None;
            }
            let next = (pos + 1..stack.len())
                .find(|&i| self.stack_entry_is_open_call(&stack[i]))
                .unwrap_or(stack.len());
            let previous = &stack[pos + 1..next];
            let signatures = entry.call_signatures();
            inputs = if let Some(context) = context.filter(|_| next == stack.len()) {
                let targets = if inputs.is_empty() { &context.results } else { &inputs };
                self.parameter_alternatives(
                    &signatures, previous.len(), result.or(context.result), targets, &context.known,
                    &context.literals, context.arity, entry.expr.span,
                )
            } else {
                let known = earlier_argument_types(previous).collect::<Vec<_>>();
                let literals = literal_arguments(previous).collect::<Vec<_>>();
                self.parameter_alternatives(
                    &signatures, previous.len(), result, &inputs, &known, &literals, None, entry.expr.span,
                )
            };
            result = if inputs.is_empty() {
                self.next_parameter_type(entry, previous, result)
            } else {
                None
            };
            pos = next;
        }
        // 後続引数や部分注釈から得た型を保持する。候補ごとに未確定の型変数を
        // 独立させ、一つの経路での具体化を他の経路に持ち込まない。
        if let Some(hint) = hint {
            inputs.retain_mut(|input| {
                let mark = self.ctx.checkpoint();
                let candidate = self.independent_type(input.ty);
                let required = self.independent_type(hint);
                if self.ctx.unify(candidate, required).is_err() {
                    self.ctx.rollback(mark);
                    return false;
                }
                self.ctx.commit(mark);
                input.ty = self.ctx.resolve_id(candidate);
                true
            });
        }
        if inputs.is_empty() {
            return None;
        }
        let Some(literal) = character else {
            return self.match_producer_targets(producer, args, &inputs, true).map(Ok);
        };
        // 戻り値と文字の仮引数が同じ型変数ならば、各結果型を指定して
        // 署名、実引数、文字の範囲と effect を照合してから型を決める。
        let mut matches = self.matching_inputs(producer, args, &inputs, true)?;
        let first = matches.next()?;
        let mut results = Vec::new();
        for other in matches {
            if !self.ctx.same_type(first.ty, other.ty)
                && !results.iter().any(|&ty| self.ctx.same_type(ty, other.ty))
            {
                results.push(other.ty);
            }
        }
        if results.is_empty() {
            return Some(Ok(first.ty));
        }
        results.push(first.ty);
        let mut alternatives = results.iter().map(|&ty| {
            format!("`%{}`", type_name(self.ctx, ty))
        }).collect::<Vec<_>>();
        alternatives.sort();
        let choices = alternatives.join(" or ");
        let diagnostic = type_error(
            TypeDiagnosticCode::OverloadAmbiguous,
            "multiple definitions accept this generic call with different character types",
            first.consumer,
        ).with_secondary_label(literal, Some("this character can have multiple types".into()))
            .with_help(format!("annotate the character literal with {choices}"));
        let origin = EntryOrigin::AmbiguousCharacter { literal, results: results.into_boxed_slice() };
        Some(Err((diagnostic, origin)))
    }
}

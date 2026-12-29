//! 呼び出しの結果型が複数の候補を持つときの、仮引数型の射影。
//! 外側から次の引数に必要な型だけを伝え、同じ型に至る経路は区別しない。

use alloc::vec::Vec;

use super::{
    earlier_argument_types, BlockChecker, CallSignature, StackEntry, TypeExpectation, TypeId,
    TypeKind,
};
use crate::typecheck::model::AssignKind;

impl BlockChecker<'_> {
    /// 共通の型がなくても、宣言ごとの仮引数の型は内側の候補を制限できる。
    /// 空の列は追加の制約がないことを示す。無制約の型変数を受け取れる宣言が
    /// 一つでもあれば、その宣言が他の型も受け取れる可能性を残す。
    pub(super) fn parameter_alternatives(
        &mut self,
        signatures: &[CallSignature<'_>],
        index: usize,
        result: Option<TypeId>,
        alternatives: &[TypeId],
        known: &[(usize, TypeId)],
        arity: Option<usize>,
    ) -> Vec<TypeId> {
        if alternatives.is_empty() && signatures.len() < 2 {
            return Vec::new();
        }
        let mut inputs = Vec::new();
        let targets = alternatives
            .iter()
            .copied()
            .map(Some)
            .chain(alternatives.is_empty().then_some(result));
        for target in targets {
            for &signature in signatures {
                let Some((params, _)) =
                    self.projected_signature(signature, Some(index), target, known, arity)
                else {
                    continue;
                };
                let input = self.ctx.resolve_id(params[index]);
                if matches!(self.ctx.get_ref(input), TypeKind::Var(_))
                    && !self.ctx.is_rigid_parameter(input)
                {
                    return Vec::new();
                }
                if !inputs.iter().any(|&ty| self.ctx.same_type(ty, input)) {
                    inputs.push(input);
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
        pipe: &[TypeId],
        hint: Option<TypeId>,
        producer: &mut StackEntry,
        args: &[StackEntry],
    ) -> Option<TypeId> {
        let mut pos = expected.map_or(base, |e| base.max(e.base_depth()));
        if pipe.is_empty() {
            // 直上の呼び出しだけの制約は nested_result_expectation が検査した。
            let immediate = self.pending_consumer(stack, stack.len(), pos)?;
            if !stack[pos..immediate]
                .iter()
                .any(|e| self.is_unresolved_overloaded_callable_entry(e))
            {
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
            let known = earlier_argument_types(previous).collect::<Vec<_>>();
            inputs = self.parameter_alternatives(
                &entry.call_signatures(),
                previous.len(),
                result,
                &inputs,
                &known,
                None,
            );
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
                let candidate = self.independent_type(*input);
                let required = self.independent_type(hint);
                if self.ctx.unify(candidate, required).is_err() {
                    self.ctx.rollback(mark);
                    return false;
                }
                self.ctx.commit(mark);
                *input = self.ctx.resolve_id(candidate);
                true
            });
        }
        if inputs.is_empty() {
            return None;
        }
        self.match_producer_targets(producer, args, &inputs)
    }
}

//! 実際に呼び出せる候補の間で effect を照合する。
//! 型変数とリテラルを仮に照合しても、関数本体の effect 推論には反映しない。

use alloc::vec;
use alloc::vec::Vec;

use crate::typecheck::hir_finalize::type_contains_unbound_var_outside;
use crate::typecheck::model::EntryOrigin;
use crate::typecheck::overload_narrowing::{has_pure_candidate, prefer_pure};

use super::{
    combined_effect, earlier_argument_types, BlockChecker, CallSignature,
    Effect, LiteralArgument, ParameterAlternative, StackEntry, TypeId, TypeKind,
};

/// 内側と外側の候補ごとに、適合する相手が要求する最小の effect を保持する。
/// 型か effect が未確定の経路は、純粋な候補を選べる場合も保持する。
#[derive(Clone, Copy, Default)]
struct CandidateMatches {
    found: bool,
    effect: Option<Effect>,
}

impl CandidateMatches {
    fn accept(&mut self, effect: Option<Effect>) {
        if !self.found || effect == Some(Effect::Pure) || self.effect == Some(Effect::Impure) {
            self.effect = effect;
        }
        self.found = true;
    }

    fn viable(self, prefer_pure: bool) -> bool {
        self.found && (!prefer_pure || self.effect != Some(Effect::Impure))
    }
}

impl BlockChecker<'_> {
    /// 整数と文字の表現範囲と、型が確定した残りの実引数で各署名を検査する。
    /// 同じ型変数を共有する総称関数を介する場合も、整数の既定幅は最後に選ぶ。
    pub(super) fn complete_literal_candidates<'a>(
        &mut self,
        signatures: &[CallSignature<'a>],
        index: usize,
        expected: Option<TypeId>,
        known: &[(usize, TypeId)],
        literals: &[LiteralArgument],
        arity: Option<usize>,
    ) -> Option<Vec<CallSignature<'a>>> {
        if self.current_effect != Effect::Pure || signatures.len() <= 1
            || !literals.iter().any(|arg| arg.index == index)
            || !signatures.iter().any(|s| s.effect(self.ctx) == Some(Effect::Impure))
            || !signatures.iter().any(|s| s.effect(self.ctx) == Some(Effect::Pure))
        {
            return None;
        }
        let mut viable = Vec::new();
        for &signature in signatures {
            let mark = self.ctx.checkpoint();
            if let Some((params, result)) = self.projected_signature(signature, Some(index), expected, known, arity) {
                if params.len() != known.len() + literals.len()
                    || params.iter().chain([&result]).any(|&ty| {
                        type_contains_unbound_var_outside(self.ctx, ty, &[])
                    })
                {
                    self.ctx.rollback(mark);
                    return None;
                }
                if self.literal_arguments_fit(literals, &params) {
                    viable.push(signature);
                }
            }
            self.ctx.rollback(mark);
        }
        let count = viable.len();
        prefer_pure(self.current_effect, &mut viable, |s| s.effect(self.ctx));
        (viable.len() < count).then_some(viable)
    }

    /// 内側のリテラルは内側の仮引数で照合する。外側が受け取るのは
    /// その結果だけであり、構築関数の入力幅は演算ごとに異なり得る。
    fn accepts_producer_result(
        &mut self,
        producer: CallSignature<'_>,
        target: TypeId,
        known: &[(usize, TypeId)],
        args: &[StackEntry],
    ) -> bool {
        let mark = self.ctx.checkpoint();
        let matches = self.projected_signature_with_literals(
            producer, None, Some(target), known, Some(args.len()), args,
        ).is_some();
        self.ctx.rollback(mark);
        matches
    }

    /// 型に適合する組を順に検査し、候補数の和に比例する記憶領域を使う。
    pub(super) fn matching_inputs(
        &mut self,
        inner: &mut StackEntry,
        args: &[StackEntry],
        targets: &[ParameterAlternative],
        complete: bool,
    ) -> Option<impl Iterator<Item = ParameterAlternative>> {
        if targets.is_empty() {
            return None;
        }
        let arguments = earlier_argument_types(args).collect::<Vec<_>>();
        let producers = inner.call_signatures();
        let mut viable = vec![CandidateMatches::default(); producers.len()];
        let mut inputs = Vec::new();
        for target in targets {
            let mut matches = CandidateMatches::default();
            for (&producer, accepted) in producers.iter().zip(&mut viable) {
                if self.accepts_producer_result(producer, target.ty, &arguments, args) {
                    let effect = combined_effect(target.effect, producer.effect(self.ctx));
                    matches.accept(effect);
                    accepted.accept(effect);
                }
            }
            if matches.found {
                inputs.push((*target, matches));
            }
        }
        // どの組も適合しない場合は、通常の候補選択で不一致を診断する。
        if inputs.is_empty() {
            return None;
        }
        let pure = complete && has_pure_candidate(
            self.current_effect, inputs.iter().map(|(_, accepted)| accepted.effect),
        );
        if viable.iter().any(|accepted| !accepted.viable(pure)) {
            if let EntryOrigin::CallCandidates(bindings) = &mut inner.origin {
                *bindings = core::mem::take(bindings)
                    .into_vec()
                    .into_iter()
                    .zip(viable)
                    .filter_map(|(binding, accepted)| accepted.viable(pure).then_some(binding))
                    .collect();
            }
        }
        Some(inputs.into_iter()
            .filter_map(move |(target, accepted)| accepted.viable(pure).then_some(target)))
    }

    pub(super) fn match_producer_targets(
        &mut self,
        inner: &mut StackEntry,
        args: &[StackEntry],
        targets: &[ParameterAlternative],
        complete: bool,
    ) -> Option<TypeId> {
        let mut types = self.matching_inputs(inner, args, targets, complete)?.map(|input| input.ty);
        let first = types.next()?;
        let common = types.try_fold(first, |a, b| self.merge_expected_argument_type(a, b))?;
        (!matches!(self.ctx.get(common), TypeKind::Var(_)) || self.ctx.is_rigid_parameter(common))
            .then_some(common)
    }
}

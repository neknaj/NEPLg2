use alloc::vec::Vec;

use crate::ast::Effect;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::env::{same_callable_signature_and_bounds, BindingKind};
use super::integer::IntegerPreference;
use super::overload_candidate::{
    OverloadAmbiguityReason, OverloadCandidate, OverloadCandidateNarrowingStage,
};
use super::signature::{function_signature_string, type_contains_unbound_var};

macro_rules! overload_narrowing_log {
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

pub(super) fn signature_effect(ctx: &TypeCtx, signature: TypeId) -> Option<Effect> {
    match ctx.get_ref(ctx.resolve_id(signature)) {
        TypeKind::Function { effect, .. } => Some(*effect),
        _ => None,
    }
}

pub(super) fn has_pure_candidate(
    current_effect: Effect,
    mut effects: impl Iterator<Item = Option<Effect>>,
) -> bool {
    current_effect == Effect::Pure && effects.any(|effect| effect == Some(Effect::Pure))
}

/// 純粋な候補が確定した場合だけ、effect が不適合と分かる候補を除く。
/// 全候補が不適合なら、通常の呼び出し位置で診断するために候補を残す。
pub(super) fn prefer_pure<T>(
    current_effect: Effect,
    candidates: &mut Vec<T>,
    effect: impl Fn(&T) -> Option<Effect>,
) -> OverloadCandidateNarrowingStage {
    if candidates.len() <= 1 || !matches!(current_effect, Effect::Pure) {
        return OverloadCandidateNarrowingStage::InitialCandidates;
    }
    if has_pure_candidate(current_effect, candidates.iter().map(&effect)) {
        candidates.retain(|candidate| effect(candidate) != Some(Effect::Impure));
    }
    OverloadCandidateNarrowingStage::PreferPureFunction
}

/// 型、値域、trait、effect の制約を満たした候補の間で整数の既定型を適用する。
/// 型変数を元に戻した後も、候補の照合時に記録した各実引数の適合度を使用する。
pub(super) fn narrow_call_candidates<'b>(
    ctx: &TypeCtx,
    current_effect: Effect,
    name: &str,
    mut candidates: Vec<(OverloadCandidate<'b>, IntegerPreference)>,
) -> Result<OverloadCandidate<'b>, OverloadAmbiguityReason<'b>> {
    let stage = prefer_pure(current_effect, &mut candidates, |(c, _)| signature_effect(ctx, c.binding.ty));
    let preference = candidates.iter()
        .map(|(_, rank)| *rank)
        .max()
        .unwrap_or(IntegerPreference::Other);
    let candidates = candidates
        .into_iter()
        .filter_map(|(candidate, rank)| (rank == preference).then_some(candidate))
        .collect();
    finish_narrowing(ctx, name, candidates, stage)
}

pub(super) fn narrow_overload_candidates<'b>(
    ctx: &TypeCtx,
    current_effect: Effect,
    name: &str,
    mut candidates: Vec<OverloadCandidate<'b>>,
) -> Result<OverloadCandidate<'b>, OverloadAmbiguityReason<'b>> {
    let stage = prefer_pure(current_effect, &mut candidates, |c| signature_effect(ctx, c.binding.ty));
    finish_narrowing(ctx, name, candidates, stage)
}

fn finish_narrowing<'b>(
    ctx: &TypeCtx,
    name: &str,
    mut candidates: Vec<OverloadCandidate<'b>>,
    mut last_narrowing_stage: OverloadCandidateNarrowingStage,
) -> Result<OverloadCandidate<'b>, OverloadAmbiguityReason<'b>> {
    if candidates.len() > 1 {
        // 同じ実体への複数の参照だけをまとめる。異なるモジュールの定義は
        // シグネチャと trait 制約が一致しても別の候補として扱う。
        let mut dedup: Vec<OverloadCandidate<'_>> = Vec::new();
        for candidate in candidates {
            let binding = candidate.binding;
            let BindingKind::Func {
                symbol, type_param_bounds, ..
            } = &binding.kind
            else {
                unreachable!("overload candidates are functions");
            };
            if !dedup.iter().any(|previous| {
                matches!(&previous.binding.kind, BindingKind::Func { symbol: other, .. } if other == symbol)
                    && same_callable_signature_and_bounds(
                        ctx,
                        previous.binding,
                        binding.ty,
                        type_param_bounds,
                    )
            }) {
                dedup.push(candidate);
            }
        }
        candidates = dedup;
        last_narrowing_stage = OverloadCandidateNarrowingStage::SignatureDedup;
    }
    if candidates.len() > 1 {
        let ordinary: Vec<OverloadCandidate<'_>> = candidates
            .iter()
            .filter(|b| b.field_accessor.is_none())
            .cloned()
            .collect();
        if !ordinary.is_empty() {
            candidates = ordinary;
        }
        last_narrowing_stage = OverloadCandidateNarrowingStage::PreferOrdinaryFunction;
    }
    if candidates.len() > 1 {
        let concrete: Vec<OverloadCandidate<'_>> = candidates
            .iter()
            .filter(|b| !type_contains_unbound_var(ctx, b.binding.ty))
            .cloned()
            .collect();
        if !concrete.is_empty() {
            candidates = concrete;
        }
        last_narrowing_stage = OverloadCandidateNarrowingStage::PreferConcreteSignature;
    }
    if candidates.len() > 1 {
        let min_type_params = candidates
            .iter()
            .map(|b| b.type_param_count)
            .min()
            .unwrap_or(0);
        candidates = candidates
            .into_iter()
            .filter(|b| b.type_param_count == min_type_params)
            .collect();
        last_narrowing_stage = OverloadCandidateNarrowingStage::PreferFewerTypeParameters;
    }
    if candidates.len() > 1 {
        if crate::log::is_verbose() {
            for candidate in &candidates {
                overload_narrowing_log!(
                    "overload debug: specificity '{}' candidate {} score={}",
                    name,
                    function_signature_string(ctx, candidate.binding.ty),
                    candidate.instantiated_specificity
                );
            }
        }
        let max_specificity = candidates
            .iter()
            .map(|b| b.instantiated_specificity)
            .max()
            .unwrap_or(0);
        candidates = candidates
            .into_iter()
            .filter(|b| b.instantiated_specificity == max_specificity)
            .collect();
        last_narrowing_stage = OverloadCandidateNarrowingStage::PreferInstantiatedSpecificity;
    }
    if candidates.len() > 1 {
        let max_declared_specificity = candidates
            .iter()
            .map(|b| b.declared_specificity)
            .max()
            .unwrap_or(0);
        candidates = candidates
            .into_iter()
            .filter(|b| b.declared_specificity == max_declared_specificity)
            .collect();
        last_narrowing_stage = OverloadCandidateNarrowingStage::PreferDeclaredSpecificity;
    }
    if candidates.len() > 1 {
        return Err(OverloadAmbiguityReason::after_stage(
            last_narrowing_stage,
            candidates,
        ));
    }

    Ok(candidates[0])
}

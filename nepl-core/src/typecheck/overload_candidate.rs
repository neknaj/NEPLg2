use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId, TypeKind};

use super::binding_rules::function_user_param_specificity;
use super::env::{Binding, BindingKind};
use super::traits::TraitBound;
use super::FieldAccessorKind;

#[derive(Clone, Copy)]
pub(super) struct OverloadCandidate<'b> {
    pub(super) binding: &'b Binding,
    pub(super) type_param_count: usize,
    pub(super) instantiated_specificity: usize,
    pub(super) declared_specificity: usize,
    pub(super) field_accessor: Option<FieldAccessorKind>,
}

impl<'b> OverloadCandidate<'b> {
    /// 型引数を代入した候補と、宣言時の候補の両方について仮引数の具体度を記録する。
    pub(super) fn from_instantiation(
        ctx: &TypeCtx,
        binding: &'b Binding,
        instantiated: TypeId,
        arity: usize,
    ) -> Self {
        let type_param_count = match ctx.get_ref(ctx.resolve_id(binding.ty)) {
            TypeKind::Function { type_params, .. } => type_params.len(),
            _ => 0,
        };
        Self {
            binding,
            type_param_count,
            instantiated_specificity: function_user_param_specificity(ctx, instantiated, arity),
            declared_specificity: function_user_param_specificity(ctx, binding.ty, arity),
            field_accessor: match &binding.kind {
                BindingKind::Func { field_accessor, .. } => *field_accessor,
                _ => None,
            },
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum OverloadCandidateRejection {
    NotFunction,
    TypeArgumentCount,
    UserArity,
    DeclaredExpectedResult,
    InstantiatedNotFunction,
    ArgumentType { index: usize, out_of_range: bool },
    ArgumentAndBound,
    ExpectedResult,
    GenericConstraintConflict,
    TraitBoundUndetermined,
    TraitBoundUnsatisfied,
}

#[derive(Clone, Copy)]
enum OverloadCandidateMaterializationPhase {
    BeforeInstantiation,
    AfterInstantiation,
}

impl OverloadCandidateRejection {
    fn materialization_phase(self) -> OverloadCandidateMaterializationPhase {
        match self {
            OverloadCandidateRejection::NotFunction
            | OverloadCandidateRejection::TypeArgumentCount
            | OverloadCandidateRejection::UserArity
            | OverloadCandidateRejection::DeclaredExpectedResult => {
                OverloadCandidateMaterializationPhase::BeforeInstantiation
            }
            OverloadCandidateRejection::InstantiatedNotFunction
            | OverloadCandidateRejection::ArgumentType { .. }
            | OverloadCandidateRejection::ArgumentAndBound
            | OverloadCandidateRejection::ExpectedResult
            | OverloadCandidateRejection::GenericConstraintConflict
            | OverloadCandidateRejection::TraitBoundUndetermined
            | OverloadCandidateRejection::TraitBoundUnsatisfied => {
                OverloadCandidateMaterializationPhase::AfterInstantiation
            }
        }
    }
}

pub(super) const MAX_CANDIDATES: usize = 4;

/// 結果型を満たし、先頭から最も多くの引数が一致した候補を記録する。
/// 型推論の巻き戻し後にも有効な宣言の添字だけを保存する。
#[derive(Default)]
pub(super) struct ArgumentRejections {
    pub(super) index: usize,
    pub(super) count: usize,
    pub(super) out_of_range: bool,
    declarations: [usize; MAX_CANDIDATES],
}

impl ArgumentRejections {
    fn record(&mut self, declaration: usize, index: usize, out_of_range: bool) {
        if index < self.index {
            return;
        }
        if index > self.index {
            self.index = index;
            self.count = 0;
        }
        self.out_of_range = (self.count == 0 || self.out_of_range) && out_of_range;
        if self.count < MAX_CANDIDATES {
            self.declarations[self.count] = declaration;
        }
        self.count += 1;
    }

    pub(super) fn declarations<'b>(&self, bindings: &'b [Binding]) -> Vec<&'b Binding> {
        self.declarations
            .iter()
            .take(self.count)
            .map(|&i| &bindings[i])
            .collect()
    }
}

pub(super) enum CandidateTraitFailure {
    Undetermined,
    Unsatisfied {
        target_ty: TypeId,
        bound: TraitBound,
    },
}

pub(super) struct UnsatisfiedBound {
    pub(super) declaration: usize,
    pub(super) target: String,
    pub(super) required: String,
}

#[derive(Default)]
pub(super) struct OverloadCandidateStats {
    pub(super) considered: usize,
    pub(super) materialized: usize,
    pub(super) accepted: usize,
    rejected_before_materialization: usize,
    rejected_after_materialization: usize,
    not_function: usize,
    type_argument_count: usize,
    user_arity: usize,
    declared_expected_result: usize,
    instantiated_not_function: usize,
    arguments: ArgumentRejections,
    expected_result: usize,
    generic_constraint_conflict: usize,
    trait_bound_undetermined: usize,
    pub(super) trait_bound_unsatisfied: usize,
    pub(super) failed_bounds: Vec<UnsatisfiedBound>,
}

impl OverloadCandidateStats {
    pub(super) fn record_considered(&mut self) {
        self.considered += 1;
    }

    pub(super) fn record_materialized(&mut self) {
        self.materialized += 1;
    }

    pub(super) fn record_accepted(&mut self) {
        self.accepted += 1;
    }

    pub(super) fn record_rejection(&mut self, reason: OverloadCandidateRejection) {
        match reason.materialization_phase() {
            OverloadCandidateMaterializationPhase::BeforeInstantiation => {
                self.rejected_before_materialization += 1
            }
            OverloadCandidateMaterializationPhase::AfterInstantiation => {
                self.rejected_after_materialization += 1
            }
        }
        match reason {
            OverloadCandidateRejection::NotFunction => self.not_function += 1,
            OverloadCandidateRejection::TypeArgumentCount => self.type_argument_count += 1,
            OverloadCandidateRejection::UserArity => self.user_arity += 1,
            OverloadCandidateRejection::DeclaredExpectedResult => {
                self.declared_expected_result += 1
            }
            OverloadCandidateRejection::InstantiatedNotFunction => {
                self.instantiated_not_function += 1
            }
            OverloadCandidateRejection::ArgumentAndBound => {}
            OverloadCandidateRejection::ArgumentType {
                index,
                out_of_range,
            } => {
                self.arguments
                    .record(self.considered - 1, index, out_of_range);
            }
            OverloadCandidateRejection::ExpectedResult => self.expected_result += 1,
            OverloadCandidateRejection::GenericConstraintConflict => {
                self.generic_constraint_conflict += 1
            }
            OverloadCandidateRejection::TraitBoundUndetermined => {
                self.trait_bound_undetermined += 1
            }
            OverloadCandidateRejection::TraitBoundUnsatisfied => self.trait_bound_unsatisfied += 1,
        }
    }

    pub(super) fn rejected_only_by_result(&self) -> bool {
        self.considered > 0 && self.declared_expected_result + self.expected_result == self.considered
    }

    pub(super) fn closest_argument_rejections(&self) -> Option<&ArgumentRejections> {
        (self.arguments.count > 0
            && self.trait_bound_unsatisfied == 0
            && self.trait_bound_undetermined == 0)
            .then_some(&self.arguments)
    }

    pub(super) fn pre_materialized_rejections(&self) -> usize {
        self.rejected_before_materialization
    }

    pub(super) fn rejected_only_by_type_argument_count(&self) -> bool {
        self.type_argument_count > 0 && self.type_argument_count == self.considered
    }

    pub(super) fn needs_type_for_trait_bound(&self) -> bool {
        self.accepted == 0 && self.trait_bound_undetermined > 0
    }

    /// 引数型と戻り値型の両方が一致した候補だけがこの検査に到達する。
    /// 具体化した型 ID は巻き戻しまでに表示用の文字列へ変換する。
    pub(super) fn record_trait_rejection(&mut self, ctx: &TypeCtx, failure: CandidateTraitFailure) {
        match failure {
            CandidateTraitFailure::Undetermined => {
                self.record_rejection(OverloadCandidateRejection::TraitBoundUndetermined);
            }
            CandidateTraitFailure::Unsatisfied { target_ty, bound } => {
                self.record_rejection(OverloadCandidateRejection::TraitBoundUnsatisfied);
                if self.accepted == 0 && self.failed_bounds.len() < MAX_CANDIDATES {
                    self.failed_bounds.push(UnsatisfiedBound {
                        declaration: self.considered - 1,
                        target: crate::diagnostic::type_display::type_name(ctx, target_ty),
                        required: bound.display_name(ctx),
                    });
                }
            }
        }
    }

    pub(super) fn assert_materialization_guard(&self) {
        debug_assert!(self.materialized + self.pre_materialized_rejections() <= self.considered);
    }
}

#[derive(Clone, Copy)]
pub(super) enum OverloadCandidateNarrowingStage {
    InitialCandidates,
    PreferPureFunction,
    SignatureDedup,
    PreferOrdinaryFunction,
    PreferConcreteSignature,
    PreferFewerTypeParameters,
    PreferInstantiatedSpecificity,
    PreferDeclaredSpecificity,
}

impl OverloadCandidateNarrowingStage {
    fn diagnostic_label(self) -> &'static str {
        match self {
            OverloadCandidateNarrowingStage::InitialCandidates => "initial candidate filtering",
            OverloadCandidateNarrowingStage::PreferPureFunction => "pure function preference",
            OverloadCandidateNarrowingStage::SignatureDedup => "signature deduplication",
            OverloadCandidateNarrowingStage::PreferOrdinaryFunction => {
                "ordinary function preference"
            }
            OverloadCandidateNarrowingStage::PreferConcreteSignature => {
                "concrete signature preference"
            }
            OverloadCandidateNarrowingStage::PreferFewerTypeParameters => {
                "type parameter count preference"
            }
            OverloadCandidateNarrowingStage::PreferInstantiatedSpecificity => {
                "instantiated specificity preference"
            }
            OverloadCandidateNarrowingStage::PreferDeclaredSpecificity => {
                "declared specificity preference"
            }
        }
    }
}

pub(super) struct OverloadAmbiguityReason<'b> {
    after_stage: OverloadCandidateNarrowingStage,
    pub(super) remaining_candidates: Vec<OverloadCandidate<'b>>,
}

impl<'b> OverloadAmbiguityReason<'b> {
    pub(super) fn after_stage(
        after_stage: OverloadCandidateNarrowingStage,
        remaining_candidates: Vec<OverloadCandidate<'b>>,
    ) -> Self {
        Self {
            after_stage,
            remaining_candidates,
        }
    }

    pub(super) fn debug_description(&self) -> String {
        format!(
            "ambiguous overload after {} ({} candidates remain)",
            self.after_stage.diagnostic_label(),
            self.remaining_candidates.len()
        )
    }
}

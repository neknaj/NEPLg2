use crate::diagnostic::type_display::type_name;
use crate::diagnostic::Diagnostic;
use alloc::format;
use alloc::vec::Vec;

use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId};

use super::type_argument_inference::{
    resolve_type_arguments_from_constraints, TypeArgumentConflict, TypeArgumentConstraint,
    TypeArgumentResolution,
};
use super::type_expectation::TypeExpectation;
use super::StackEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GenericCallConstraintSource {
    Argument { index: usize },
    ExpectedResult { expectation: TypeExpectation },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct GenericCallConstraint {
    source: GenericCallConstraintSource,
    declared: TypeId,
    instantiated: TypeId,
    actual: TypeId,
    span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GenericCallConstraintViolation {
    Argument { index: usize, span: Span },
    ExpectedResult { span: Span },
}

impl GenericCallConstraintViolation {
    pub(super) fn diagnostic_code(self) -> TypeDiagnosticCode {
        match self {
            GenericCallConstraintViolation::Argument { .. } => TypeDiagnosticCode::ArgumentMismatch,
            GenericCallConstraintViolation::ExpectedResult { .. } => {
                TypeDiagnosticCode::AnnotationMismatch
            }
        }
    }

    pub(super) fn span(self) -> Span {
        match self {
            GenericCallConstraintViolation::Argument { span, .. }
            | GenericCallConstraintViolation::ExpectedResult { span } => span,
        }
    }
}

impl GenericCallConstraint {
    pub(super) fn argument(
        index: usize,
        declared: TypeId,
        instantiated: TypeId,
        actual: TypeId,
        span: Span,
    ) -> Self {
        Self {
            source: GenericCallConstraintSource::Argument { index },
            declared,
            instantiated,
            actual,
            span,
        }
    }

    pub(super) fn expected_result(
        declared: TypeId,
        instantiated: TypeId,
        expectation: TypeExpectation,
        call_span: Span,
    ) -> Self {
        Self {
            source: GenericCallConstraintSource::ExpectedResult { expectation },
            declared,
            instantiated,
            actual: expectation.target(),
            span: expectation.diagnostic_span(call_span),
        }
    }

    pub(super) fn check(self, ctx: &mut TypeCtx) -> Result<(), GenericCallConstraintViolation> {
        ctx.unify(self.instantiated, self.actual)
            .map(|_| ())
            .map_err(|_| self.violation())
    }

    pub(super) fn error(self, ctx: &TypeCtx, name: &str) -> Diagnostic {
        let violation = self.violation();
        let parameter = type_name(ctx, self.instantiated);
        let value = type_name(ctx, self.actual);
        let message = match violation {
            GenericCallConstraintViolation::Argument { index, .. } => format!(
                "argument {} of `{name}` must have type `{parameter}`, found `{value}`",
                index + 1
            ),
            GenericCallConstraintViolation::ExpectedResult { .. } => {
                format!("`{name}` returns `{parameter}`, but this expression requires `{value}`")
            }
        };
        super::diagnostics::type_error(violation.diagnostic_code(), message, violation.span())
    }

    /// 先読みで型変数を拘束した後続の実引数も、矛盾を説明する根拠である。
    /// 候補の棄却後には単一化を進めず、既に型が確定した引数の制約だけを補う。
    pub(super) fn complete_argument_evidence(
        constraints: &mut Vec<Self>,
        args: &[StackEntry],
        declared: &[TypeId],
        instantiated: &[TypeId],
        rejected: usize,
    ) -> Option<TypeArgumentConstraint> {
        if !args[..=rejected].iter().any(StackEntry::is_contextual_literal) {
            return None;
        }
        let rejected_type = constraints.last()?.type_argument_constraint();
        for (index, arg) in args.iter().enumerate().skip(rejected + 1) {
            if !arg.is_contextual_literal() {
                constraints.push(Self::argument(
                    index, declared[index], instantiated[index], arg.ty, arg.expr.span,
                ));
            }
        }
        // 複数の確定型が矛盾する場合、整数の既定幅を理由に別の矛盾を報告しない。
        constraints.sort_by_key(|constraint| match constraint.source {
            GenericCallConstraintSource::Argument { index } => args[index].is_contextual_literal(),
            GenericCallConstraintSource::ExpectedResult { .. } => false,
        });
        Some(rejected_type)
    }

    pub(super) fn type_argument_constraint(self) -> TypeArgumentConstraint {
        match self.source {
            GenericCallConstraintSource::Argument { .. }
            | GenericCallConstraintSource::ExpectedResult { .. } => {
                TypeArgumentConstraint::new(self.declared, self.actual)
            }
        }
    }

    fn violation(self) -> GenericCallConstraintViolation {
        match self.source {
            GenericCallConstraintSource::Argument { index } => {
                GenericCallConstraintViolation::Argument {
                    index,
                    span: self.span,
                }
            }
            GenericCallConstraintSource::ExpectedResult { .. } => {
                GenericCallConstraintViolation::ExpectedResult { span: self.span }
            }
        }
    }
}

impl TypeArgumentConflict {
    /// 相反する制約ごとに実引数を一つ示す。型変数が複合型の一部でも、
    /// その型変数に対する要求を示し、実引数全体の型と区別する。
    pub(super) fn label_arguments(
        self,
        ctx: &TypeCtx,
        mut diagnostic: Diagnostic,
        constraints: &[GenericCallConstraint],
    ) -> Diagnostic {
        let mut witnesses = Vec::new();
        for constraint in constraints {
            let GenericCallConstraintSource::Argument { index } = constraint.source else {
                continue;
            };
            let Some((param, ty)) = self.requirement(ctx, constraint.type_argument_constraint()) else {
                continue;
            };
            let span = constraint.span;
            if span.is_empty() || span == diagnostic.primary.span
                || witnesses.iter().any(|&(_, other, _, seen)| span == other || ctx.same_type(ty, seen))
            {
                continue;
            }
            witnesses.push((index, span, param, ty));
            if witnesses.len() == 2 {
                break;
            }
        }
        witnesses.sort_by_key(|&(index, ..)| index);
        for (index, span, param, ty) in witnesses {
            diagnostic = diagnostic.with_secondary_label(
                span,
                Some(format!(
                    "argument {} requires `{}` to be `{}`",
                    index + 1,
                    type_name(ctx, param),
                    type_name(ctx, ty),
                )),
            );
        }
        diagnostic
    }
}

pub(super) fn resolve_generic_type_args_from_constraints(
    ctx: &TypeCtx,
    type_params: &[TypeId],
    fallback_args: Vec<TypeId>,
    constraints: &[GenericCallConstraint],
) -> TypeArgumentResolution {
    let type_argument_constraints = constraints
        .iter()
        .copied()
        .map(GenericCallConstraint::type_argument_constraint)
        .collect::<Vec<_>>();
    resolve_type_arguments_from_constraints(
        ctx,
        type_params,
        fallback_args,
        &type_argument_constraints,
    )
}

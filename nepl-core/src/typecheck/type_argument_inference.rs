use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId};

use super::traits::infer_type_param_from_instantiated_pair;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TypeArgumentConstraint {
    original: TypeId,
    actual: TypeId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TypeArgumentConflict {
    type_param: TypeId,
    first: TypeId,
    second: TypeId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TypeArgumentInference {
    NoEvidence,
    Unique(TypeId),
    Conflict(TypeArgumentConflict),
}

pub(super) struct TypeArgumentResolution {
    pub(super) resolved_args: Vec<TypeId>,
    pub(super) conflicts: Vec<TypeArgumentConflict>,
}

impl TypeArgumentConstraint {
    pub(super) fn new(original: TypeId, actual: TypeId) -> Self {
        Self { original, actual }
    }

    fn infer_for_type_param(self, ctx: &TypeCtx, target_tp: TypeId) -> Option<TypeId> {
        infer_type_param_from_instantiated_pair(ctx, self.original, self.actual, target_tp)
    }
}

impl TypeArgumentConflict {
    fn new(type_param: TypeId, first: TypeId, second: TypeId) -> Self {
        Self {
            type_param,
            first,
            second,
        }
    }

    /// 矛盾する二つの型のいずれかを要求した制約だけを診断に用いる。
    pub(super) fn requirement(
        self,
        ctx: &TypeCtx,
        constraint: TypeArgumentConstraint,
    ) -> Option<(TypeId, TypeId)> {
        let ty = constraint.infer_for_type_param(ctx, self.type_param)?;
        (ctx.same_type(ty, self.first) || ctx.same_type(ty, self.second))
            .then_some((self.type_param, ty))
    }

    pub(super) fn diagnostic_message(self, ctx: &TypeCtx) -> String {
        format!(
            "type parameter `{}` would have to be both `{}` and `{}`",
            crate::diagnostic::type_display::type_name(ctx, self.type_param),
            crate::diagnostic::type_display::type_name(ctx, self.first),
            crate::diagnostic::type_display::type_name(ctx, self.second)
        )
    }
}

impl TypeArgumentInference {
    fn merge(self, ctx: &TypeCtx, candidate: Option<TypeId>, type_param: TypeId) -> Self {
        match (self, candidate) {
            (TypeArgumentInference::Conflict(conflict), _) => {
                TypeArgumentInference::Conflict(conflict)
            }
            (current, None) => current,
            (TypeArgumentInference::NoEvidence, Some(candidate)) => {
                TypeArgumentInference::Unique(ctx.resolve_id(candidate))
            }
            (TypeArgumentInference::Unique(current), Some(candidate)) => {
                let candidate = ctx.resolve_id(candidate);
                if ctx.same_type(current, candidate) {
                    TypeArgumentInference::Unique(ctx.resolve_id(current))
                } else {
                    TypeArgumentInference::Conflict(TypeArgumentConflict::new(
                        type_param, current, candidate,
                    ))
                }
            }
        }
    }
}

pub(super) fn resolve_type_arguments_from_constraints(
    ctx: &TypeCtx,
    type_params: &[TypeId],
    fallback_args: Vec<TypeId>,
    constraints: &[TypeArgumentConstraint],
) -> TypeArgumentResolution {
    let mut resolved_args = fallback_args
        .into_iter()
        .map(|ty| ctx.resolve_id(ty))
        .collect::<Vec<_>>();
    let mut conflicts = Vec::new();
    if type_params.len() != resolved_args.len() {
        return TypeArgumentResolution {
            resolved_args,
            conflicts,
        };
    }

    for (idx, tp) in type_params.iter().enumerate() {
        let mut inference = TypeArgumentInference::NoEvidence;
        for constraint in constraints.iter().copied() {
            inference = inference.merge(ctx, constraint.infer_for_type_param(ctx, *tp), *tp);
        }
        match inference {
            TypeArgumentInference::NoEvidence => {}
            TypeArgumentInference::Unique(inferred) => {
                resolved_args[idx] = ctx.resolve_id(inferred);
            }
            TypeArgumentInference::Conflict(conflict) => conflicts.push(conflict),
        }
    }

    TypeArgumentResolution {
        resolved_args,
        conflicts,
    }
}

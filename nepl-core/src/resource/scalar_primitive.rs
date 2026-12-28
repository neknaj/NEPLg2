use super::model::{ResourceCallTarget, ResourceI32RelationOp, ResourceScalar};
pub(super) use crate::scalar_primitives::{
    BooleanPrimitive, I32ArithmeticPrimitive, I32ComparisonPrimitive,
};

impl ResourceCallTarget {
    pub(super) fn scalar(&self) -> Option<ResourceScalar> {
        match self {
            Self::User { scalar, .. } => *scalar,
            Self::Builtin { .. } | Self::Trait { .. } => None,
        }
    }
}

impl ResourceScalar {
    pub(super) fn arithmetic(self) -> Option<I32ArithmeticPrimitive> {
        match self {
            Self::Arithmetic(op) => Some(op),
            Self::Boolean(_) | Self::Comparison(_) => None,
        }
    }

    pub(super) fn stable_name(self) -> &'static str {
        match self {
            Self::Arithmetic(I32ArithmeticPrimitive::Add) => "i32.add",
            Self::Arithmetic(I32ArithmeticPrimitive::Sub) => "i32.sub",
            Self::Arithmetic(I32ArithmeticPrimitive::Mul) => "i32.mul",
            Self::Comparison(I32ComparisonPrimitive::Eq) => "i32.eq",
            Self::Comparison(I32ComparisonPrimitive::Ne) => "i32.ne",
            Self::Comparison(I32ComparisonPrimitive::Lt) => "i32.lt_s",
            Self::Comparison(I32ComparisonPrimitive::Le) => "i32.le_s",
            Self::Comparison(I32ComparisonPrimitive::Gt) => "i32.gt_s",
            Self::Comparison(I32ComparisonPrimitive::Ge) => "i32.ge_s",
            Self::Boolean(BooleanPrimitive::And) => "bool.and",
            Self::Boolean(BooleanPrimitive::Or) => "bool.or",
        }
    }
}

impl I32ArithmeticPrimitive {
    pub(super) fn from_resource_call_target(target: &ResourceCallTarget) -> Option<Self> {
        target.scalar()?.arithmetic()
    }
}

impl I32ComparisonPrimitive {
    pub(super) const fn relation_op(self) -> ResourceI32RelationOp {
        match self {
            Self::Eq => ResourceI32RelationOp::Eq,
            Self::Ne => ResourceI32RelationOp::Ne,
            Self::Lt => ResourceI32RelationOp::Lt,
            Self::Le => ResourceI32RelationOp::Le,
            Self::Gt => ResourceI32RelationOp::Gt,
            Self::Ge => ResourceI32RelationOp::Ge,
        }
    }
}

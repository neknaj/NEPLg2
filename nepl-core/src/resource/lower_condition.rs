use alloc::vec;

use crate::hir::{HirExpr, HirExprKind};
use crate::types::TypeId;

use super::lower::{place_from_expr_skeleton, LoweringContext};
use super::model::{
    Place, PlaceRoot, ResourceConditionFact, ResourceI32RelationOp, ResourceOp, ResourceScalar,
};
use super::scalar_primitive::{BooleanPrimitive, I32ComparisonPrimitive};

pub(super) fn resource_condition_fact(
    cond: &HirExpr,
    ctx: &LoweringContext,
    i32_ty: TypeId,
    output: Option<&Place>,
    ops: &[ResourceOp],
) -> Option<ResourceConditionFact> {
    condition_from_operands(cond, ctx, i32_ty, output, &mut ops.iter().rev())
}

// 引数を左から順に評価してから呼び出し命令を置くため、逆順では親、右、左の順に
// 対応する結果が現れる。複合条件でも同じ命令を再探索しない。
fn condition_from_operands<'a>(
    cond: &HirExpr,
    ctx: &LoweringContext,
    i32_ty: TypeId,
    output: Option<&Place>,
    ops: &mut impl Iterator<Item = &'a ResourceOp>,
) -> Option<ResourceConditionFact> {
    let cond = condition_value_expr(cond)?;
    if let HirExprKind::LiteralBool(value) = &cond.kind {
        return Some(ResourceConditionFact::Constant(*value));
    }
    let HirExprKind::Call { args, .. } = &cond.kind else {
        return None;
    };
    let [left, right] = args.as_slice() else {
        return None;
    };
    let (operation, operands) = binary_operands(ops, output?)?;
    if let ResourceScalar::Boolean(boolean) = operation {
        let right = condition_from_operands(right, ctx, i32_ty, Some(&operands[1]), ops);
        let left = condition_from_operands(left, ctx, i32_ty, Some(&operands[0]), ops);
        if left.is_none() && right.is_none() {
            return None;
        }
        let facts = vec![
            left.unwrap_or(ResourceConditionFact::Unknown),
            right.unwrap_or(ResourceConditionFact::Unknown),
        ];
        return Some(match boolean {
            BooleanPrimitive::Or => ResourceConditionFact::Any(facts),
            BooleanPrimitive::And => ResourceConditionFact::All(facts),
        });
    }
    let ResourceScalar::Comparison(comparison) = operation else {
        return None;
    };
    if operands.iter().any(|place| place.ty != i32_ty) {
        return None;
    }
    comparison_value_condition_fact(comparison, left, right, ctx)
        .or_else(|| relation_condition_fact(left, right, ctx, comparison.relation_op()))
        .or_else(|| {
            // 計算した値と定数関数の戻り値にはソース上の変数が存在しない。
            // 比較に実際に渡した二つの一時値を参照し、式を再評価しない。
            let [left, right] = operands;
            Some(ResourceConditionFact::I32Relation {
                left: left.clone(),
                op: comparison.relation_op(),
                right: right.clone(),
            })
        })
}

fn binary_operands<'a>(
    ops: &mut impl Iterator<Item = &'a ResourceOp>,
    output: &Place,
) -> Option<(ResourceScalar, &'a [Place; 2])> {
    let (target, args) = ops.find_map(|op| match op {
        ResourceOp::Call {
            output: result,
            target,
            args,
            ..
        } if result == output => Some((target, args)),
        _ => None,
    })?;
    Some((target.scalar()?, args.as_slice().try_into().ok()?))
}

fn zero_comparison_fact(
    comparison: I32ComparisonPrimitive,
    left: &HirExpr,
    right: &HirExpr,
    ctx: &LoweringContext,
) -> Option<ResourceConditionFact> {
    let place = if literal_i32_is_zero(left) {
        condition_place(right, ctx)?
    } else if literal_i32_is_zero(right) {
        condition_place(left, ctx)?
    } else {
        return None;
    };
    Some(match comparison {
        I32ComparisonPrimitive::Eq => ResourceConditionFact::EqZero { place },
        I32ComparisonPrimitive::Ne => ResourceConditionFact::NeZero { place },
        I32ComparisonPrimitive::Lt
        | I32ComparisonPrimitive::Le
        | I32ComparisonPrimitive::Gt
        | I32ComparisonPrimitive::Ge => return None,
    })
}

fn relation_condition_fact(
    left: &HirExpr,
    right: &HirExpr,
    ctx: &LoweringContext,
    op: ResourceI32RelationOp,
) -> Option<ResourceConditionFact> {
    let left = condition_place(left, ctx)?;
    let right = condition_place(right, ctx)?;
    Some(ResourceConditionFact::I32Relation { left, op, right })
}

fn comparison_value_condition_fact(
    comparison: I32ComparisonPrimitive,
    left: &HirExpr,
    right: &HirExpr,
    ctx: &LoweringContext,
) -> Option<ResourceConditionFact> {
    match comparison {
        I32ComparisonPrimitive::Eq | I32ComparisonPrimitive::Ne => {
            zero_comparison_fact(comparison, left, right, ctx)
        }
        I32ComparisonPrimitive::Lt if literal_i32_is_zero(left) => {
            condition_place(right, ctx).map(|place| ResourceConditionFact::Positive { place })
        }
        I32ComparisonPrimitive::Lt if literal_i32_is_zero(right) => {
            condition_place(left, ctx).map(|place| ResourceConditionFact::Negative { place })
        }
        I32ComparisonPrimitive::Lt if matches!(right.kind, HirExprKind::LiteralI32(1)) => {
            condition_place(left, ctx).map(|place| ResourceConditionFact::NonPositive { place })
        }
        I32ComparisonPrimitive::Le if literal_i32_is_zero(right) => {
            condition_place(left, ctx).map(|place| ResourceConditionFact::NonPositive { place })
        }
        I32ComparisonPrimitive::Le if literal_i32_is_zero(left) => {
            condition_place(right, ctx).map(|place| ResourceConditionFact::NonNegative { place })
        }
        I32ComparisonPrimitive::Gt if literal_i32_is_zero(left) => {
            condition_place(right, ctx).map(|place| ResourceConditionFact::Negative { place })
        }
        I32ComparisonPrimitive::Gt if literal_i32_is_zero(right) => {
            condition_place(left, ctx).map(|place| ResourceConditionFact::Positive { place })
        }
        I32ComparisonPrimitive::Ge if matches!(right.kind, HirExprKind::LiteralI32(1)) => {
            condition_place(left, ctx).map(|place| ResourceConditionFact::Positive { place })
        }
        I32ComparisonPrimitive::Ge if literal_i32_is_zero(right) => {
            condition_place(left, ctx).map(|place| ResourceConditionFact::NonNegative { place })
        }
        I32ComparisonPrimitive::Lt
        | I32ComparisonPrimitive::Le
        | I32ComparisonPrimitive::Gt
        | I32ComparisonPrimitive::Ge => None,
    }
}

fn condition_place(expr: &HirExpr, ctx: &LoweringContext) -> Option<Place> {
    let place = place_from_expr_skeleton(expr, ctx);
    (!matches!(place.root, PlaceRoot::Unknown)).then_some(place)
}

fn literal_i32_is_zero(expr: &HirExpr) -> bool {
    matches!(expr.kind, HirExprKind::LiteralI32(0))
}

fn condition_value_expr(expr: &HirExpr) -> Option<&HirExpr> {
    match &expr.kind {
        HirExprKind::Block(block) => block
            .lines
            .iter()
            .rev()
            .find(|line| !line.drop_result)
            .and_then(|line| condition_value_expr(&line.expr)),
        _ => Some(expr),
    }
}

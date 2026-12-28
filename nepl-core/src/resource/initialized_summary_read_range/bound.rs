//! バイト数に直接使われた列挙子の値について、読み出しと書き込みの上限を求める。
//! 同じ列挙子を構築する全経路で、同じ不変引数が上限であることを確認する。

use alloc::vec;

use crate::resource::condition_fact::simple_condition_value_constraint;
use crate::resource::initialized_alias_relation_op::{relation_negation, relation_reverse};
use crate::resource::initialized_summary::RawCellInitializationFunctionSummaryIndex;
use crate::resource::initialized_summary_read_guard::{Operand, ReadInputs};
use crate::resource::model::{
    AggregateKind, I32ValueCondition, Place, PlaceRoot, ResourceCallTarget, ResourceConditionFact,
    ResourceI32RelationOp, ResourceOp, ResourceTerminator,
};
use crate::resource::variant_name::{match_pattern_variant_name, variant_names_match};
use crate::types::TypeCtx;

pub(super) fn read_limit(
    types: &TypeCtx,
    caller: &ReadInputs<'_>,
    summaries: &RawCellInitializationFunctionSummaryIndex<'_>,
    count: &Place,
) -> Option<Operand> {
    if !matches!(count.root, PlaceRoot::Temporary(_))
        || !count.projections.is_empty()
        || types.resolve_id(count.ty) != types.i32()
    {
        return None;
    }
    let [block] = caller.function().blocks.as_slice() else { return None };
    // 同じ束縛名を持つ別の枝と区別するため、実引数の一時値を生成した命令を探す。
    // 代入や借用を挟まず、呼び出し結果を直接 match した場合に限る。
    let mut paths = vec![block.ops.as_slice()];
    while let Some(ops) = paths.pop() {
        for (index, op) in ops.iter().enumerate() {
            match op {
                ResourceOp::Branch { then_ops, else_ops, .. } => {
                    paths.push(then_ops);
                    paths.push(else_ops);
                }
                ResourceOp::Match { scrutinee, scrutinee_is_borrow_target: false, arms, .. } => {
                    for arm in arms {
                        paths.push(&arm.ops);
                        let Some(bind) = &arm.bind_local else { continue };
                        if read_source(&arm.ops, count) != Some(bind) {
                            continue;
                        }
                        let variant = match_pattern_variant_name(&arm.pattern)?;
                        let ResourceOp::Call {
                            output, target: ResourceCallTarget::User { name, .. }, args, ..
                        } = ops[..index].iter().rev().find(|op| {
                            !matches!(op, ResourceOp::Expr { .. })
                        })? else { return None };
                        if output != scrutinee {
                            return None;
                        }
                        let callee = summaries.read_inputs(name)?;
                        let parameter = payload_limit(types, callee, &variant)?;
                        let operand = caller.operand(args.get(parameter)?)?;
                        return operand.valid(types, &caller.function().params).then_some(operand);
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// 一時値が同じ局所変数からの読み出しであり、それ以前に変数が変化していない。
fn read_source<'a>(ops: &'a [ResourceOp], value: &Place) -> Option<&'a Place> {
    for op in ops {
        match op {
            ResourceOp::Read { output, source, .. } if output == value => return Some(source),
            ResourceOp::Read { .. } | ResourceOp::Expr { .. } | ResourceOp::CallEffect { .. } => {}
            _ => return None,
        }
    }
    None
}

pub(in crate::resource) fn payload_limit(
    types: &TypeCtx,
    callee: &ReadInputs<'_>,
    variant: &str,
) -> Option<usize> {
    let [block] = callee.function().blocks.as_slice() else { return None };
    let ResourceTerminator::Return { value: Some(value), .. } = &block.terminator else {
        return None;
    };
    let mut limit = None;
    let mut paths = vec![(block.ops.as_slice(), value, None)];
    while let Some((ops, result, guard)) = paths.pop() {
        if !matches!(result.root, PlaceRoot::Temporary(_)) || !result.projections.is_empty() {
            return None;
        }
        let last = ops.iter().rev().find(|op| {
            !matches!(op, ResourceOp::EndScope { .. } | ResourceOp::Expr { .. })
        })?;
        match last {
            ResourceOp::Branch {
                output, condition_fact, then_ops, then_value, else_ops, else_value, ..
            } if output == result => {
                paths.push((then_ops.as_slice(), then_value, condition_fact.as_ref().map(|f| (f, true))));
                paths.push((else_ops.as_slice(), else_value, condition_fact.as_ref().map(|f| (f, false))));
            }
            ResourceOp::Construct {
                output, kind: AggregateKind::Enum { variant: tag, .. }, inputs, ..
            } if output == result => {
                if !variant_names_match(tag, variant) {
                    continue;
                }
                let [payload] = inputs.as_slice() else { return None };
                if types.resolve_id(payload.ty) != types.i32() {
                    return None;
                }
                let source = if callee.operand(payload) == Some(Operand::Literal(0)) {
                    None
                } else {
                    Some(read_source(ops, payload)?)
                };
                let (fact, truth) = guard?;
                let max = guarded_maximum(source, fact, truth)?;
                let Operand::Parameter(index) = callee.operand(max)? else { return None };
                if types.resolve_id(max.ty) != types.i32() || limit.is_some_and(|n| n != index) {
                    return None;
                }
                limit = Some(index);
            }
            _ => return None,
        }
    }
    limit
}

/// 真と確定した論理積と、偽と確定した論理和では、各項の真偽を確定できる。
/// 0 を直接返す枝では、同じ引数がこの枝でも非負であることを要求する。
fn guarded_maximum<'a>(
    source: Option<&Place>,
    guard: &'a ResourceConditionFact,
    truth: bool,
) -> Option<&'a Place> {
    use ResourceConditionFact::{All, Any, I32Relation};
    let mut stack = vec![guard];
    while let Some(fact) = stack.pop() {
        match (fact, truth) {
            (All(parts), true) | (Any(parts), false) => stack.extend(parts),
            (I32Relation { left, op, right }, _) => {
                let Some(source) = source else { continue };
                let relation = if truth { *op } else { relation_negation(*op) };
                let (relation, upper) = if left == source {
                    (relation, right)
                } else if right == source {
                    (relation_reverse(relation), left)
                } else {
                    continue;
                };
                if matches!(relation, ResourceI32RelationOp::Lt | ResourceI32RelationOp::Le) {
                    return Some(upper);
                }
            }
            _ if source.is_none() => {
                if let Some((place, I32ValueCondition::EqZero | I32ValueCondition::NonNegative
                    | I32ValueCondition::Positive)) = simple_condition_value_constraint(fact, truth)
                {
                    return Some(place);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests;

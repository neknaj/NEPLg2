//! 連続したバイトの書き込みが完了した枝を検査する。
//!
//! 前進時は [0, i)、後退時は [i, n) が初期化済みである。カーソルを
//! 更新する経路では境界の 1 バイトを先に書く。停止しただけでは全範囲の
//! 初期化を保証できないため、反復後に反対側の端点との一致を要求する。
use crate::resource::cell_state_raw_range::{InitializedRawByteRange, InitializedRawRangeUnit};
use crate::resource::compiler_memory_place::mem_ptr_raw_field_place;
use crate::resource::initialized::ResourceCheckEngine;
use crate::resource::initialized_summary_read_guard::Operand;
use crate::resource::model::{
    Place, ResourceConditionFact as Fact, ResourceI32RelationOp as Relation, ResourceLocal,
    ResourceOp,
};

mod step;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Forward,
    Backward,
}

pub(super) fn completed(
    engine: &ResourceCheckEngine<'_>,
    params: &[ResourceLocal],
    before: &[ResourceOp],
    condition: Option<&Fact>,
    truth: bool,
) -> Option<InitializedRawByteRange> {
    let condition = condition?;
    let at = before
        .iter()
        .rposition(|op| matches!(op, ResourceOp::Loop { .. }))?;
    let ResourceOp::Loop {
        condition_ops,
        condition_fact: Some(bound),
        body_ops,
        ..
    } = &before[at]
    else {
        return None;
    };
    // 入口以外の代入や、条件を評価する際の副作用は対象外とする。
    let setup = &before[..at];
    if !condition_ops.iter().chain(&before[at + 1..]).all(scalar)
        || !setup
            .iter()
            .all(|op| scalar(op) || matches!(op, ResourceOp::DeclareLocal { .. }))
    {
        return None;
    }
    let inputs = engine.raw_init_summaries.read_inputs(engine.function)?;
    for op in setup {
        let ResourceOp::DeclareLocal {
            place: index,
            mutable: true,
            initializer: Some(initial),
            ..
        } = op
        else {
            continue;
        };
        if engine.types.resolve_id(index.ty) != engine.types.i32() {
            continue;
        }
        let direction = match inputs.operand(initial) {
            Some(Operand::Literal(0)) => Direction::Forward,
            Some(Operand::Parameter(_)) => Direction::Backward,
            _ => continue,
        };
        for (number, param) in params.iter().enumerate() {
            let count = &param.place;
            if param.mutable || engine.types.resolve_id(count.ty) != engine.types.i32() {
                continue;
            }
            let valid = match direction {
                Direction::Forward => {
                    implies(bound, true, &|fact| ordered(fact, index, count))
                        && implies(condition, truth, &|fact| equal(fact, index, count))
                }
                Direction::Backward => {
                    inputs.operand(initial) == Some(Operand::Parameter(number))
                        && implies(bound, true, &|fact| positive(fact, index))
                        && implies(condition, truth, &|fact| zero(fact, index))
                }
            };
            if !valid {
                continue;
            }
            let address = step::destination(engine, params, body_ops, index, direction)?;
            return Some(InitializedRawByteRange {
                address: mem_ptr_raw_field_place(engine.types, address, engine.types.i32()),
                count: count.clone(),
                unit: InitializedRawRangeUnit::Bytes,
                ty: engine.types.u8(),
            });
        }
    }
    None
}

fn scalar(op: &ResourceOp) -> bool {
    match op {
        ResourceOp::Read { .. } | ResourceOp::Expr { .. } => true,
        ResourceOp::CallEffect { effect, .. } => effect.is_proof_pure(),
        ResourceOp::Call { target, effect, .. } => {
            effect.is_proof_pure() && target.scalar().is_some()
        }
        _ => false,
    }
}

/// 論理積が真、または論理和が偽なら全項について真偽が確定する。
/// それ以外の場合、全ての候補が同じ条件を保証するときだけ採用する。
fn implies(fact: &Fact, truth: bool, test: &impl Fn(&Fact) -> Option<bool>) -> bool {
    match (fact, truth) {
        (Fact::All(parts), true) | (Fact::Any(parts), false) => {
            parts.iter().any(|part| implies(part, truth, test))
        }
        (Fact::Any(parts), true) | (Fact::All(parts), false) => {
            !parts.is_empty() && parts.iter().all(|part| implies(part, truth, test))
        }
        _ => test(fact) == Some(truth),
    }
}

fn ordered(fact: &Fact, index: &Place, count: &Place) -> Option<bool> {
    match fact {
        Fact::I32Relation {
            left,
            op: Relation::Lt,
            right,
        } if left == index && right == count => Some(true),
        Fact::I32Relation {
            left,
            op: Relation::Gt,
            right,
        } if left == count && right == index => Some(true),
        _ => None,
    }
}

fn equal(fact: &Fact, index: &Place, count: &Place) -> Option<bool> {
    let Fact::I32Relation { left, op, right } = fact else {
        return None;
    };
    if !(left == index && right == count || left == count && right == index) {
        return None;
    }
    match op {
        Relation::Eq => Some(true),
        Relation::Ne => Some(false),
        _ => None,
    }
}

fn positive(fact: &Fact, index: &Place) -> Option<bool> {
    matches!(fact, Fact::Positive { place } if place == index).then_some(true)
}

fn zero(fact: &Fact, index: &Place) -> Option<bool> {
    match fact {
        Fact::EqZero { place } if place == index => Some(true),
        Fact::NeZero { place } if place == index => Some(false),
        _ => None,
    }
}

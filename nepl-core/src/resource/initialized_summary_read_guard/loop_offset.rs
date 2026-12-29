//! 可変添字の読み出し位置を、反復の先頭で成立する条件に対応付ける。
//! 同一反復で添字が更新される前の値にだけ、その反復の上限を適用する。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use super::loop_window::LoopWindow;
use super::{Operand, ReadInputs};
use crate::resource::collection_slot_summary_build_range_step::loop_body_increment_step;
use crate::resource::model::{
    visit_ops, visit_ops_with_prefix, BorrowKind, Place, PlaceRoot, ResourceConditionFact,
    ResourceI32RelationOp, ResourceId, ResourceOp,
};

#[derive(Clone, Copy)]
pub(in crate::resource) enum LoopOffset {
    Below(Operand),
    Unknown,
}

/// 補助表を作成するのは、反復する変位を実際に検査するときだけである。
/// 同じ反復の各読み出しは上限と入口で成立した比較を共有する。
#[derive(Default)]
pub(super) struct LoopReads {
    offsets: BTreeMap<ResourceId, (LoopOffset, Option<usize>)>,
    windows: Vec<LoopWindow>,
}

impl LoopReads {
    pub(super) fn get(&self, id: &ResourceId) -> Option<(LoopOffset, Option<&LoopWindow>)> {
        let (offset, window) = self.offsets.get(id)?;
        Some((*offset, window.and_then(|index| self.windows.get(index))))
    }
}

pub(super) fn collect(inputs: &ReadInputs<'_>) -> LoopReads {
    let mut result = LoopReads::default();
    let seeds = nonnegative_seeds(inputs);
    for block in &inputs.function().blocks {
        visit_ops_with_prefix(&block.ops, &mut |prefix, op| {
            let ResourceOp::Loop { condition_ops, condition, condition_fact, body_ops, .. } = op else {
                return;
            };
            let mut writes = BTreeSet::new();
            let mut mark = |op: &ResourceOp| {
                if let Some(target) = written_local(op) {
                    writes.insert(target.clone());
                }
            };
            visit_ops(condition_ops, &mut mark);
            visit_ops(body_ops, &mut mark);
            if writes.is_empty() {
                return;
            }
            // 変位と基底の初回の別名を次の反復へ持ち越さない。
            // 添字と真偽値だけを更新する走査に限って、局所の上限を共有する。
            let mut values = writes.iter().filter(|place| place.ty != condition.ty);
            let index = match (values.next(), values.next()) {
                (Some(place), None) => Some(place),
                _ => None,
            };
            let mut window_id = None;
            let mut changed = BTreeSet::new();
            let mut bounds = BTreeMap::new();
            let mut condition_reads = BTreeMap::new();
            for (ops, guard) in [
                (condition_ops, None),
                (body_ops, condition_fact.as_ref()),
            ] {
                visit_ops_with_prefix(ops, &mut |_, op| {
                    if let Some(target) = written_local(op) {
                        changed.insert(target.clone());
                    }
                    let ResourceOp::Read { source, output, .. } = op else { return };
                    let PlaceRoot::Temporary(id) = output.root else { return };
                    if !writes.contains(source) {
                        return;
                    }
                    // リテラルとの比較は呼び出しに渡した一時値を参照する。
                    // 条件部で直接読み出した変数だけを記録し、本体で同じ値が
                    // 保たれている間だけ、その変数に比較の上限を適用する。
                    if guard.is_none() && condition_fact.is_some() {
                        condition_reads.insert(output, source);
                    }
                    let bound = guard.filter(|_| !changed.contains(source)).and_then(|fact| {
                        *bounds.entry(source.clone()).or_insert_with(|| {
                            upper_bound(inputs, fact, source, &condition_reads, &writes, || {
                                seeds.contains(source) && increments_once(body_ops, source)
                            })
                        })
                    });
                    let offset = bound.and_then(|limit| inputs.operand(limit))
                        .map_or(LoopOffset::Unknown, LoopOffset::Below);
                    let window = bound.filter(|_| index == Some(source)).map(|limit| {
                        *window_id.get_or_insert_with(|| {
                            let id = result.windows.len();
                            result.windows.push(LoopWindow {
                                limit: limit.clone(),
                                comparisons: LoopWindow::entry_comparisons(
                                    prefix, condition_ops, condition,
                                ),
                            });
                            id
                        })
                    });
                    result.offsets.insert(id, (offset, window));
                });
            }
        });
    }
    result
}

/// 初期値が非負で、関数内の更新が一箇所だけの局所変数を列挙する。
/// 可変借用は更新に数え、更新の形を検査する際に除外する。
fn nonnegative_seeds(inputs: &ReadInputs<'_>) -> BTreeSet<Place> {
    let mut seeds = BTreeSet::new();
    let mut declared = BTreeSet::new();
    let mut changed = BTreeSet::new();
    let mut excluded = BTreeSet::new();
    for block in &inputs.function().blocks {
        visit_ops(&block.ops, &mut |op| {
            if let ResourceOp::DeclareLocal { place, mutable, initializer, .. } = op {
                if !declared.insert(place.clone()) {
                    excluded.insert(place.clone());
                } else if *mutable
                    && initializer.as_ref().and_then(|p| inputs.literal(p)).is_some_and(|v| v >= 0)
                {
                    seeds.insert(place.clone());
                }
            } else if let Some(place) = written_local(op) {
                if !changed.insert(place.clone()) {
                    excluded.insert(place.clone());
                }
            }
        });
    }
    seeds.retain(|p| !excluded.contains(p));
    seeds
}

/// 比較 i < n が真なら i ≤ i32::MAX - 1 である。更新が i + 1 の一回に
/// 限られるとき、加算はオーバーフローせず、次の反復でも i は非負である。
fn increments_once(body: &[ResourceOp], index: &Place) -> bool {
    let start = body.iter().rposition(|op| matches!(op,
        ResourceOp::Branch { .. } | ResourceOp::Loop { .. }
            | ResourceOp::Match { .. } | ResourceOp::IndirectCall { .. }
    )).map_or(0, |i| i + 1);
    loop_body_increment_step(&body[start..], index).is_some()
}

fn written_local(op: &ResourceOp) -> Option<&Place> {
    match op {
        ResourceOp::Assign { target, .. }
        | ResourceOp::Borrow { kind: BorrowKind::Unique, source: target, .. }
            if target.projections.is_empty() && matches!(target.root, PlaceRoot::Local(_)) =>
        {
            Some(target)
        }
        _ => None,
    }
}

fn upper_bound<'a>(
    inputs: &ReadInputs<'_>,
    guard: &'a ResourceConditionFact,
    source: &Place,
    condition_reads: &BTreeMap<&Place, &Place>,
    writes: &BTreeSet<Place>,
    inductive: impl FnOnce() -> bool,
) -> Option<&'a Place> {
    use ResourceConditionFact::{All, I32Relation, NonNegative, Positive};
    use ResourceI32RelationOp::{Gt, Lt};

    let is_index = |value: &Place| {
        value == source || condition_reads.get(value).copied() == Some(source)
    };
    let mut nonnegative = false;
    let mut upper = None;
    let mut stack = alloc::vec![guard];
    while let Some(fact) = stack.pop() {
        match fact {
            All(parts) => stack.extend(parts),
            NonNegative { place } | Positive { place } if is_index(place) => nonnegative = true,
            I32Relation { left: index, op: Lt, right: limit }
            | I32Relation { left: limit, op: Gt, right: index } if is_index(index) => {
                // 呼び出し側に渡せる上限を優先する。局所値が上限なら
                // 条件部と本体で変更されない場合に限って関数内の証明に使う。
                if inputs.operand(limit).is_some()
                    || (upper.is_none() && matches!(limit.root, PlaceRoot::Local(_))
                        && limit.projections.is_empty() && !writes.contains(limit))
                {
                    upper = Some(limit);
                }
            }
            _ => {}
        }
    }
    upper.filter(|_| nonnegative || inductive())
}

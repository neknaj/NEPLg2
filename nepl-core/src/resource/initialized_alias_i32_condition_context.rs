use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;

use super::initialized_alias_i32_condition_memo::{
    I32OffsetReachableMemo, I32OffsetSourceMemo, I32OffsetTargetMemo, ScalarAliasMemo,
};
use super::model::{I32ValueCondition, Place, ResourceI32RelationOp};

pub(super) type I32RelationNeighbors = Rc<[(ResourceI32RelationOp, Place)]>;

#[derive(Default)]
pub(super) struct I32ConditionQueryContext {
    query_indices: BTreeMap<Place, usize>,
    queries: Vec<PlaceQueries>,
    value_memo: BTreeMap<Place, Option<i32>>,
    pub(super) equality_sources: Option<[bool; CONDITIONS]>,
    pub(super) relations: BTreeMap<Place, I32RelationNeighbors>,
    pub(super) scalar_alias_memo: ScalarAliasMemo,
    pub(super) offset_source_memo: I32OffsetSourceMemo,
    pub(super) offset_target_memo: I32OffsetTargetMemo,
    pub(super) offset_reachable_memo: I32OffsetReachableMemo,
}

/// 同じ格納位置に対して、条件の種類と偽の導出を許すかどうかを区別する。
/// 外側の None は未照会、Some で包んだ None は照会済みの未確定を表す。
const CONDITIONS: usize = 6;
type Answers = [[Option<Option<bool>>; 2]; CONDITIONS];

#[derive(Default)]
struct PlaceQueries {
    direct: [Option<Option<bool>>; CONDITIONS],
    active: [[bool; 2]; CONDITIONS],
    by_depth: Vec<(usize, Answers)>,
}

pub(super) fn condition_index(condition: I32ValueCondition) -> usize {
    use I32ValueCondition::{EqZero, NeZero, Negative, NonNegative, NonPositive, Positive};
    match condition {
        EqZero => 0,
        NeZero => 1,
        Positive => 2,
        NonPositive => 3,
        Negative => 4,
        NonNegative => 5,
    }
}

impl I32ConditionQueryContext {
    /// 同一の格納位置は一度だけ登録する。再帰中に別の位置が追加されても、
    /// 登録順と深さの表は末尾にだけ追加するため、取得済みの添字は変わらない。
    /// 計算済みの結果を優先し、探索中の同一条件への再入は深さを問わず打ち切る。
    pub(super) fn resolve_condition(
        &mut self,
        place: &Place,
        condition: I32ValueCondition,
        depth: usize,
        derive_false: bool,
        direct: impl FnOnce(&mut Self) -> Option<bool>,
        derive: impl FnOnce(&mut Self) -> Option<bool>,
    ) -> Option<bool> {
        let index = if let Some(index) = self.query_indices.get(place) {
            *index
        } else {
            let index = self.queries.len();
            self.queries.push(PlaceQueries::default());
            self.query_indices.insert(place.clone(), index);
            index
        };
        let queries = &mut self.queries[index];
        let kind = condition_index(condition);
        let mode = usize::from(derive_false);
        let row = queries.by_depth.iter().position(|(level, _)| *level == depth);
        if let Some(result) = row.and_then(|row| queries.by_depth[row].1[kind][mode]) {
            return result;
        }
        if queries.active[kind][mode] {
            return None;
        }
        queries.active[kind][mode] = true;
        let row = row.unwrap_or_else(|| {
            queries.by_depth.push((depth, [[None; 2]; CONDITIONS]));
            queries.by_depth.len() - 1
        });

        // 定数・既知条件・変位から直接求まる値は、深さにも反証の可否にも依存しない。
        let known = match queries.direct[kind] {
            Some(truth) => truth,
            None => {
                let truth = direct(self);
                self.queries[index].direct[kind] = Some(truth);
                truth
            }
        };
        let result = known.or_else(|| derive(self));
        let queries = &mut self.queries[index];
        queries.active[kind][mode] = false;
        queries.by_depth[row].1[kind][mode] = Some(result);
        result
    }

    pub(super) fn value_result(&self, place: &Place) -> Option<Option<i32>> {
        self.value_memo.get(place).copied()
    }

    pub(super) fn memoize_value(&mut self, place: &Place, result: Option<i32>) {
        self.value_memo.insert(place.clone(), result);
    }
}

pub(super) fn i32_condition_contradictors(
    condition: I32ValueCondition,
) -> &'static [I32ValueCondition] {
    use I32ValueCondition::{EqZero, NeZero, Negative, NonNegative, NonPositive, Positive};

    match condition {
        EqZero => &[NeZero, Positive, Negative],
        NeZero => &[EqZero],
        Positive => &[EqZero, NonPositive, Negative],
        NonPositive => &[Positive],
        Negative => &[EqZero, Positive, NonNegative],
        NonNegative => &[Negative],
    }
}

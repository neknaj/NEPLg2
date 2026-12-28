use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_i32_condition_context::I32ConditionQueryContext;
use super::initialized_alias_scalar::I32KnownConditions;
use super::model::Place;

/// 検査状態が不変の間だけ別名列と直接の事実を共有する。
/// 推論の深さや探索中の経路に依存する結果はここには記録しない。
#[derive(Default)]
pub(super) struct ScalarAliasEntry {
    pub(super) aliases: Vec<Place>,
    pub(super) value: Option<Option<i32>>,
    pub(super) conditions: Option<I32KnownConditions>,
}

pub(super) type ScalarAliasMemo = BTreeMap<Place, ScalarAliasEntry>;
pub(super) type I32OffsetSourceMemo = BTreeMap<Place, Vec<(Place, i64)>>;
pub(super) type I32OffsetTargetMemo = BTreeMap<Place, Vec<(Place, i64)>>;
pub(super) type I32OffsetReachableMemo = BTreeMap<Place, Vec<(Place, i64)>>;

impl I32ConditionQueryContext {
    pub(super) fn with_scalar_aliases<R>(
        &mut self,
        aliases: &RawCellAddressAliases,
        place: &Place,
        query: impl FnOnce(&mut ScalarAliasEntry) -> R,
    ) -> R {
        if let Some(entry) = self.scalar_alias_memo.get_mut(place) {
            return query(entry);
        }
        let mut entry = ScalarAliasEntry {
            aliases: aliases.scalar_aliases_for_value(place),
            ..Default::default()
        };
        let result = query(&mut entry);
        self.scalar_alias_memo.insert(place.clone(), entry);
        result
    }

    pub(super) fn offset_sources(&self, place: &Place) -> Option<Vec<(Place, i64)>> {
        self.offset_source_memo.get(place).cloned()
    }

    pub(super) fn memoize_offset_sources(&mut self, place: &Place, sources: Vec<(Place, i64)>) {
        self.offset_source_memo.insert(place.clone(), sources);
    }

    pub(super) fn offset_targets(&self, place: &Place) -> Option<Vec<(Place, i64)>> {
        self.offset_target_memo.get(place).cloned()
    }

    pub(super) fn memoize_offset_targets(&mut self, place: &Place, targets: Vec<(Place, i64)>) {
        self.offset_target_memo.insert(place.clone(), targets);
    }

    pub(super) fn offset_reachable(&self, place: &Place) -> Option<Vec<(Place, i64)>> {
        self.offset_reachable_memo.get(place).cloned()
    }

    pub(super) fn memoize_offset_reachable(&mut self, place: &Place, reachable: Vec<(Place, i64)>) {
        self.offset_reachable_memo.insert(place.clone(), reachable);
    }
}

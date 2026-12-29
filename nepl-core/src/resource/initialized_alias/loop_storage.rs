//! 反復の前後で比較する所有領域と別名の由来

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use super::{Place, PlaceProjection, PlaceRoot, RawCellAddressAliases};
use crate::resource::cell_state::CellTable;
use crate::resource::place_utils::raw_address_view_candidate_bases;

#[cfg(test)]
mod tests;

impl RawCellAddressAliases {
    /// 数値の加減算もアドレスの変位と同じ形式を取る。領域に由来する
    /// 可能性のある根を、確定した別名、分岐ごとの別名、参照元から求める。
    fn storage_roots<'a>(&'a self, cells: &CellTable) -> BTreeSet<&'a PlaceRoot> {
        let mut edges = BTreeMap::<_, Vec<_>>::new();
        let mut live: BTreeSet<_> = self.marked.iter().map(|p| &p.root).collect();
        let mut relate = |a: &'a Place, b: &'a Place| {
            for p in [a, b] {
                if !live.contains(&p.root)
                    && (p.projections.contains(&PlaceProjection::Deref)
                        || raw_address_view_candidate_bases(p)
                            .iter()
                            .any(|base| cells.raw_address_has_tracked_storage(base)))
                {
                    live.insert(&p.root);
                }
            }
            if a.root != b.root {
                edges.entry(&a.root).or_default().push(&b.root);
                edges.entry(&b.root).or_default().push(&a.root);
            }
        };
        for group in self
            .groups
            .iter()
            .chain(self.possible_groups.iter().flatten())
        {
            if let Some((first, rest)) = group.split_first() {
                for member in rest {
                    relate(first, member);
                }
            }
        }
        for (place, origin) in self.raw_view_origins.origin_pairs() {
            relate(place, origin);
        }
        let mut todo: Vec<_> = live.iter().copied().collect();
        while let Some(root) = todo.pop() {
            if let Some(next) = edges.remove(root) {
                for other in next {
                    if live.insert(other) {
                        todo.push(other);
                    }
                }
            }
        }
        live
    }

    /// 添字だけから得た変位は所有の根拠にならない。所有者を含む構造体では
    /// 実際のアドレスを格納したフィールドと、その隣の長さを区別する。
    pub(in crate::resource) fn has_storage_origin(
        &self,
        types: &crate::types::TypeCtx,
        cells: &CellTable,
        arg: &Place,
    ) -> bool {
        let tracked = |candidate: &Place| {
            let mut base = candidate.clone();
            loop {
                if cells.raw_address_has_tracked_storage(&base)
                    || self.marked.iter().any(|owner| {
                        owner == &base
                            || crate::resource::initialized_prefix_proof::raw_address_field(
                                types, owner, &base,
                            )
                    })
                {
                    return true;
                }
                if !matches!(
                    base.projections.last(),
                    Some(PlaceProjection::StorageOffset(_))
                ) {
                    return false;
                }
                base.projections.pop();
            }
        };
        self.possible_aliases_for(arg).iter().any(|candidate| {
            tracked(candidate)
                || self
                    .raw_address_aliases_for_value(candidate)
                    .iter()
                    .any(tracked)
        })
    }

    /// 条件付きの別名のうち、追跡する領域に到達しない数値変位だけを
    /// 反復の入口から除く。確定した別名と数値の等式は保持する。
    pub(in crate::resource) fn project_loop_storage(&mut self, cells: &CellTable) {
        let Some(groups) = &self.possible_groups else {
            return;
        };
        if !groups.iter().flatten().any(|place| {
            matches!(
                place.projections.last(),
                Some(PlaceProjection::StorageOffset(_))
            )
        }) {
            return;
        }
        let live = self.storage_roots(cells);
        let certain: BTreeSet<_> = self.groups.iter().flatten().collect();
        let mut next = Vec::with_capacity(groups.len());
        // 同じ組に先頭アドレスと変位付きのアドレスがある場合、
        // 先に照合する接頭辞が変わると射影結果も変わる。組の内部順を保持する。
        for group in groups {
            let retained: Vec<_> = group
                .iter()
                .filter(|p| {
                    !matches!(
                        p.projections.last(),
                        Some(PlaceProjection::StorageOffset(_))
                    ) || live.contains(&p.root)
                        || certain.contains(*p)
                })
                .cloned()
                .collect();
            if !retained.is_empty() {
                next.push(retained);
            }
        }
        self.possible_groups = Some(next);
    }
}

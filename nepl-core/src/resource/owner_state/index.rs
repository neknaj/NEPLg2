//! 所有権の位置を起点と射影列で比較する。終点の型は読み書きの検査に使い、
//! 同じ位置の状態を別々に記録しない。診断順は元の表への挿入順に従う。

use alloc::vec::Vec;
use core::ops::Range;

use super::super::model::{OwnerStateEntry, Place, PlaceProjection, PlaceRoot};

type Path<'a> = (&'a PlaceRoot, &'a [PlaceProjection]);

fn path(place: &Place) -> Path<'_> {
    (&place.root, &place.projections)
}

// 小さい表は挿入順に直接走査し、索引の確保と更新を省略する。
const MIN_INDEXED: usize = 16;

#[derive(Debug, Clone, Default)]
pub(super) struct OwnerIndex {
    sorted: Vec<usize>,
}

impl OwnerIndex {
    /// 成功時は元の表の位置、失敗時は索引への挿入位置を返す。
    pub(super) fn locate(
        &self,
        entries: &[OwnerStateEntry],
        place: &Place,
    ) -> Result<usize, usize> {
        let key = path(place);
        if self.sorted.is_empty() {
            return entries
                .iter()
                .position(|e| path(&e.place) == key)
                .ok_or(entries.len());
        }
        self.sorted
            .binary_search_by(|&i| path(&entries[i].place).cmp(&key))
            .map(|i| self.sorted[i])
    }

    pub(super) fn inserted(&mut self, entries: &[OwnerStateEntry], position: usize) {
        if !self.sorted.is_empty() {
            self.sorted.insert(position, entries.len() - 1);
        } else if entries.len() >= MIN_INDEXED {
            self.rebuild(entries);
        }
    }

    pub(super) fn rebuild(&mut self, entries: &[OwnerStateEntry]) {
        self.sorted.clear();
        if entries.len() >= MIN_INDEXED {
            self.sorted.extend(0..entries.len());
            self.sorted
                .sort_unstable_by(|&a, &b| path(&entries[a].place).cmp(&path(&entries[b].place)));
        }
    }

    /// 同じ接頭辞の射影列は辞書順で連続する。空の範囲はその接頭辞の挿入位置を示す。
    fn range(&self, entries: &[OwnerStateEntry], prefix: Path<'_>) -> Range<usize> {
        let start = self
            .sorted
            .partition_point(|&i| path(&entries[i].place) < prefix);
        let len = self.sorted[start..].partition_point(|&i| {
            let (root, projections) = path(&entries[i].place);
            root == prefix.0 && projections.starts_with(prefix.1)
        });
        start..start + len
    }

    pub(super) fn under<'a>(
        &'a self,
        entries: &'a [OwnerStateEntry],
        prefix: &'a Place,
    ) -> impl Iterator<Item = usize> + 'a {
        let indexed = !self.sorted.is_empty();
        let range = if indexed {
            self.range(entries, path(prefix))
        } else {
            0..entries.len()
        };
        range.filter_map(move |i| {
            if indexed {
                Some(self.sorted[i])
            } else {
                entries[i].place.suffix_after(prefix).map(|_| i)
            }
        })
    }

    /// 同じ親の enum payload は variant ごとに連続するため、区間の両隣だけで
    /// 別の variant の有無を判定できる。祖先の enum についても個別に照合する。
    pub(super) fn has_sibling(&self, entries: &[OwnerStateEntry], place: &Place) -> bool {
        place.projections.iter().enumerate().any(|(depth, projection)| {
            let PlaceProjection::EnumPayload { variant } = projection else { return false };
            let sibling = |entry: &OwnerStateEntry| {
                let other = &entry.place;
                other.root == place.root
                    && other.projections.len() > depth
                    && other.projections[..depth] == place.projections[..depth]
                    && matches!(&other.projections[depth], PlaceProjection::EnumPayload { variant: v } if v != variant)
            };
            if self.sorted.is_empty() {
                return entries.iter().any(sibling);
            }
            let range = self.range(entries, (&place.root, &place.projections[..=depth]));
            let at = |&i: &usize| sibling(&entries[i]);
            self.sorted[..range.start].last().is_some_and(at)
                || self.sorted.get(range.end).is_some_and(at)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::model::{OwnerState, ResourceId, ResourceOffset};
    use crate::resource::owner_state::OwnerTable;
    use crate::types::TypeId;
    use alloc::string::String;

    fn sample(id: usize) -> Place {
        let root = Place::temporary(ResourceId((id / 6) % 2), TypeId(1));
        let outer = root.with_projection(
            PlaceProjection::EnumPayload {
                variant: String::from(["C", "A", "B"][id % 3]),
            },
            TypeId(2),
        );
        let field = outer.with_projection(
            PlaceProjection::Field {
                index: id / 12,
                offset_bytes: 4 * (id / 12),
            },
            TypeId(3),
        );
        let inner = field.with_projection(
            PlaceProjection::EnumPayload {
                variant: String::from(["Y", "X"][(id / 3) % 2]),
            },
            TypeId(4),
        );
        inner.with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Known(4)),
            TypeId(5),
        )
    }

    fn compare_searches(table: &OwnerTable) {
        let linear = OwnerIndex::default();
        let entries = table.entries();
        for id in 0..114 {
            let mut place = sample(id);
            place.ty = TypeId(99);
            loop {
                let exact = entries.iter().position(|e| path(&e.place) == path(&place));
                assert_eq!(table.index.locate(entries, &place).ok(), exact);
                let descendants = entries
                    .iter()
                    .filter(|e| {
                        e.place.root == place.root
                            && e.place.projections.len() > place.projections.len()
                            && e.place.projections.starts_with(&place.projections)
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                assert_eq!(table.has_descendant(&place), !descendants.is_empty());
                assert_eq!(table.descendant_entries(&place), descendants);
                assert_eq!(
                    table.has_tracked_state_under(&place),
                    exact.is_some() || !descendants.is_empty()
                );
                assert_eq!(
                    table.has_sibling_enum_payload_state(&place),
                    linear.has_sibling(entries, &place)
                );
                if place.projections.pop().is_none() {
                    break;
                }
            }
        }
    }

    #[test]
    fn indexed_owners_match_linear_queries_after_updates_and_removals() {
        let mut table = OwnerTable::default();
        for i in 0..97 {
            let place = sample((i * 37) % 97);
            table.set_state(&place, OwnerState::Moved);
            if (MIN_INDEXED - 1..=MIN_INDEXED + 1).contains(&(i + 1)) {
                compare_searches(&table);
            }
        }
        let mut changed = sample(37);
        changed.ty = TypeId(10);
        table.set_state(&changed, OwnerState::Freed);
        assert_eq!(table.entries().len(), 97);
        assert_eq!(table.entries()[1].place, changed);
        assert_eq!(table.state(&sample(37)), Some(OwnerState::Freed));
        compare_searches(&table);
        let mut branch = sample(3);
        branch.projections.truncate(1);
        table.forget_replaced_value(&branch);
        compare_searches(&table);
        for root in [0, 1] {
            table.forget_replaced_value(&Place::temporary(ResourceId(root), TypeId(1)));
            compare_searches(&table);
        }
        assert!(table.entries().is_empty());
    }

    #[test]
    fn merging_repeated_paths_preserves_the_first_observed_order_and_type() {
        let mut first = OwnerTable::default();
        let mut second = OwnerTable::default();
        for i in (0..48).rev() {
            first.set_state(&sample(i), OwnerState::Moved);
        }
        for i in 0..48 {
            let mut place = sample(i);
            place.ty = TypeId(33);
            second.set_state(&place, OwnerState::Moved);
        }
        let expected = first.entries().to_vec();
        let merged = OwnerTable::merge_paths(&[first, second]);
        assert_eq!(merged.entries(), expected);
        compare_searches(&merged);
    }
}

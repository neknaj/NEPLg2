//! 別名集合を経路ごとに統合し、位置の列挙順を保存する。
use super::{address_groups, push_unique_place, RawCellAddressAliases};
use alloc::vec::Vec;

/// 各表は登録時に重複を除き、同じ位置の値を更新する。最初の表の部分列は
/// その不変条件を保つため、採用した行を登録し直す必要がない。
/// 一致する先頭の行は後続に再出現しない。順序が異なる部分だけを探索する。
pub(in crate::resource) fn common_facts<'a, T: Eq + Clone + 'a>(
    mut paths: impl Iterator<Item = &'a [T]> + Clone,
) -> Vec<T> {
    let Some(first) = paths.next() else {
        return Vec::new();
    };
    if first.is_empty() {
        return Vec::new();
    }
    let mut prefix = first.len();
    for path in paths.clone() {
        if path.is_empty() {
            return Vec::new();
        }
        prefix = first[..prefix]
            .iter()
            .zip(path)
            .take_while(|(a, b)| a == b)
            .count();
    }
    let mut common = first[..prefix].to_vec();
    for fact in &first[prefix..] {
        if paths.clone().all(|path| path[prefix..].contains(fact)) {
            common.push(fact.clone());
        }
    }
    common
}

impl RawCellAddressAliases {
    pub(super) fn merge_address_groups(&mut self, paths: &[&Self]) {
        let Some((first, rest)) = paths.split_first() else {
            return;
        };
        // 最初の経路の組は既に互いに素である。位置の削除により代表が
        // 消えた組もあるため、再挿入と同様に先頭の位置だけを選び直す。
        debug_assert!(
            self.groups.is_empty() && self.possible_groups.is_none() && self.marked.is_empty()
        );
        self.groups = first.groups.clone();
        for group in &mut self.groups {
            crate::resource::initialized_alias_rank::prefer_stable_canonical(group);
        }
        self.marked = first.marked.clone();
        for path in rest {
            for group in &path.groups {
                self.union_group(group);
            }
            for marked in &path.marked {
                push_unique_place(&mut self.marked, marked);
            }
        }
        for path in paths {
            if let Some(groups) = &path.possible_groups {
                let possible = self
                    .possible_groups
                    .get_or_insert_with(|| self.groups.clone());
                for group in groups {
                    address_groups::union_group(possible, group);
                }
            }
        }
    }

    // 単独の別名集合の合併は、その位置を末尾へ移す操作に等しい。
    // 集合は最後に出現した順、印は最初に出現した順を保つ。
    pub(super) fn merge_singletons(&mut self, paths: &[&Self]) -> bool {
        use alloc::collections::BTreeSet;
        let regular = paths.iter().flat_map(|path| &path.groups);
        let possible = paths
            .iter()
            .flat_map(|path| path.possible_groups.iter().flatten());
        if paths.iter().map(|p| p.groups.len()).sum::<usize>() < 64
            || regular
                .clone()
                .chain(possible.clone())
                .any(|group| group.len() != 1)
        {
            return false;
        }
        let mut seen = BTreeSet::new();
        for group in regular.clone().rev() {
            if seen.insert(&group[0]) {
                self.groups.push(group.clone());
            }
        }
        self.groups.reverse();
        if paths.iter().any(|path| path.possible_groups.is_some()) {
            seen.clear();
            let mut groups = Vec::new();
            for group in regular.chain(possible).rev() {
                if seen.insert(&group[0]) {
                    groups.push(group.clone());
                }
            }
            groups.reverse();
            self.possible_groups = Some(groups);
        }
        seen.clear();
        for mark in paths.iter().flat_map(|p| &p.marked) {
            if seen.insert(mark) {
                self.marked.push(mark.clone());
            }
        }
        true
    }
}

#[cfg(test)]
mod independent_group_tests {
    use super::*;
    use crate::resource::model::{Place, ResourceId};
    use crate::types::TypeId;

    #[test]
    fn fact_intersection_preserves_the_first_order_after_a_permutation_or_removal() {
        let cases: &[&[u8]] = &[
            &[], &[1], &[1, 2], &[1, 2, 3], &[1, 3, 2], &[2, 3, 4], &[4, 2, 1, 3],
        ];
        assert!(common_facts::<u8>(core::iter::empty()).is_empty());
        for &first in cases {
            assert_eq!(common_facts(core::iter::once(first)), first);
            for &second in cases {
                for &third in cases {
                    let expected = first
                        .iter()
                        .copied()
                        .filter(|v| second.contains(v) && third.contains(v))
                        .collect::<Vec<_>>();
                    assert_eq!(common_facts([first, second, third].into_iter()), expected);
                }
            }
        }
    }

    #[test]
    fn equal_tables_compare_each_row_once_per_additional_path() {
        use core::cell::Cell;

        #[derive(Clone)]
        struct Counted<'a>(usize, &'a Cell<usize>);
        impl PartialEq for Counted<'_> {
            fn eq(&self, other: &Self) -> bool {
                self.1.set(self.1.get() + 1);
                self.0 == other.0
            }
        }
        impl Eq for Counted<'_> {}

        let comparisons = Cell::new(0);
        let rows = (0..96).map(|i| Counted(i, &comparisons)).collect::<Vec<_>>();
        let out = common_facts([rows.as_slice(); 4].into_iter());
        assert_eq!(out.len(), rows.len());
        assert_eq!(comparisons.get(), rows.len() * 3);
    }

    fn set(order: impl Iterator<Item = usize>) -> RawCellAddressAliases {
        let mut out = RawCellAddressAliases::default();
        for id in order {
            out.mark(&Place::temporary(ResourceId(id), TypeId(id % 4)));
        }
        out
    }

    #[test]
    fn singleton_groups_keep_last_occurrence_and_marks_keep_first() {
        for overlap in [0, 1, 19, 63, 64] {
            let a = set(0..64);
            let mut b = set((overlap..128).rev());
            let mut c = set((8..97).rev());
            c.possible_groups = Some(set(30..92).groups);
            b.possible_groups = Some(set((95..148).rev()).groups);
            for probes in [[&a, &b, &c], [&c, &a, &b], [&b, &c, &a]] {
                let mut expected = RawCellAddressAliases::default();
                expected.merge_address_groups(&probes);
                let mut direct = RawCellAddressAliases::default();
                assert!(direct.merge_singletons(&probes));
                assert_eq!(direct, expected);
                assert_eq!(RawCellAddressAliases::merge_path_refs(&probes), expected);
            }
        }
    }

    #[test]
    fn initial_groups_reselect_the_canonical_place_and_preserve_possible_aliases() {
        let local = Place::local("location".into(), TypeId(0));
        let mut first = set(0..4);
        let mut second = set((2..6).rev());
        // 代表が削除されると、先頭より後方に安定した位置が残る場合がある。
        first.groups[0].push(local.clone());
        first.possible_groups = Some(Vec::from([first.marked.clone()]));
        second.possible_groups = Some(Vec::from([second.marked.clone()]));
        let empty = RawCellAddressAliases::default();
        for paths in [
            &[&first][..],
            &[&first, &second],
            &[&second, &first],
            &[&second, &first, &second],
        ] {
            let mut direct = RawCellAddressAliases::default();
            direct.merge_address_groups(paths);
            let mut incremental = RawCellAddressAliases::default();
            let mut from_empty = Vec::from([&empty]);
            from_empty.extend_from_slice(paths);
            incremental.merge_address_groups(&from_empty);
            assert_eq!(direct, incremental);
            assert!(direct.groups.iter().any(|group| group[0] == local));
        }
    }

    #[test]
    fn a_possible_nontrivial_group_requires_the_general_union() {
        let mut a = set(0..80);
        a.possible_groups = Some(Vec::from([a.marked[..2].to_vec()]));
        let mut out = RawCellAddressAliases::default();
        assert!(!out.merge_singletons(&[&a]));
        assert_eq!(out, RawCellAddressAliases::default());
        let merged = RawCellAddressAliases::merge_path_refs(&[&a]);
        assert_eq!(merged.possible_aliases_for(&a.marked[0]).len(), 2);
    }
}

//! 別名集合を経路ごとに統合し、位置の列挙順を保存する。
use super::{address_groups, push_unique_place, RawCellAddressAliases};
use alloc::vec::Vec;

impl RawCellAddressAliases {
    pub(super) fn merge_address_groups(&mut self, paths: &[&Self]) {
        for path in paths {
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

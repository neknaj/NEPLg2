use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;

use crate::types::TypeId;

use super::effect_place_prefix::{
    groups_overlap, place_has_prefix, place_suffix_after_prefix, push_unique_places,
    replace_place_prefix,
};
use super::model::{Place, PlaceProjection};

#[path = "effect_pointer_alias_merge.rs"]
mod merge;

#[derive(Debug, Clone, Default)]
pub(super) struct RawPointerAliasTable {
    groups: Vec<Vec<Place>>,
}

impl RawPointerAliasTable {
    pub(super) fn mark(&mut self, place: &Place) {
        self.union_group(core::slice::from_ref(place));
    }

    pub(super) fn merge_paths(paths: &[RawPointerAliasTable]) -> Self {
        let (groups, places) = paths
            .iter()
            .flat_map(|path| &path.groups)
            .filter(|group| !group.is_empty())
            .fold((0, 0), |(groups, places), group| (groups + 1, places + group.len()));
        // 少数の位置や小さい二集合の統合では、索引を構築する方が比較と確保を要する。
        if groups < 2 || places <= 8 || (groups == 2 && places <= 32) {
            return Self::merge_paths_direct(paths);
        }
        merge::indexed(paths, groups, places)
    }

    fn merge_paths_direct(paths: &[RawPointerAliasTable]) -> Self {
        let mut out = RawPointerAliasTable::default();
        for path in paths {
            for group in &path.groups {
                out.union_group(group);
            }
        }
        out
    }

    pub(super) fn projection_aliases_under(
        &self,
        place: &Place,
        seed: &Place,
    ) -> Vec<(Vec<PlaceProjection>, TypeId)> {
        let mut out = Vec::new();
        for group in &self.groups {
            if !group.iter().any(|existing| existing == seed) {
                continue;
            }
            for existing in group {
                let Some(suffix) = place_suffix_after_prefix(existing, place) else {
                    continue;
                };
                push_unique_projection_alias(&mut out, suffix, existing.ty);
            }
        }
        out.sort();
        out
    }

    pub(in crate::resource) fn copy_alias(&mut self, source: &Place, target: &Place) {
        self.transfer(source, target, false);
    }

    pub(in crate::resource) fn move_alias(&mut self, source: &Place, target: &Place) {
        self.transfer(source, target, true);
    }

    /// 射影を含む別名を、上書き前の値から計算する。各集合は互いに素であり、
    /// 転送元を含む集合は転送先の根を共有するため、一度に併合できる。
    fn transfer(&mut self, source: &Place, target: &Place, moving: bool) {
        if source == target {
            return;
        }
        if moving && place_has_prefix(target, source) {
            // 移動元の消去はその下位の射影にも及ぶ。
            self.remove_place(source);
            return;
        }

        let mut projected = BTreeSet::new();
        let mut merged = Vec::new();
        let mut found = false;
        for group in &mut self.groups {
            let mut affected = false;
            group.retain(|place| {
                if let Some(replacement) = replace_place_prefix(place, source, target) {
                    affected = true;
                    if !moving || !place_has_prefix(&replacement, source) {
                        projected.insert(replacement);
                    }
                }
                !place_has_prefix(place, target) && !(moving && place_has_prefix(place, source))
            });
            if affected {
                found = true;
                merged.append(group);
            }
        }
        self.groups.retain(|group| !group.is_empty());
        if !found && !moving {
            merged.push(source.clone());
        }
        // 既存の集合から転送先とその下位の射影を除いたため、重複する可能性が
        // あるのは今回生成した射影同士だけである。
        projected.insert(target.clone());
        merged.extend(projected);
        self.groups.push(merged);
    }

    pub(super) fn group_for_or_singleton(&self, place: &Place) -> Vec<Place> {
        self.groups
            .iter()
            .find(|group| group.iter().any(|existing| existing == place))
            .cloned()
            .unwrap_or_else(|| vec![place.clone()])
    }

    fn remove_place(&mut self, place: &Place) {
        for group in &mut self.groups {
            group.retain(|existing| !place_has_prefix(existing, place));
        }
        self.groups.retain(|group| !group.is_empty());
    }

    fn union_group(&mut self, group: &[Place]) {
        let mut merged = group.to_vec();
        let mut retained = Vec::new();
        for existing in self.groups.drain(..) {
            if groups_overlap(&existing, &merged) {
                push_unique_places(&mut merged, &existing);
            } else {
                retained.push(existing);
            }
        }
        if !merged.is_empty() {
            retained.push(merged);
        }
        self.groups = retained;
    }
}

fn push_unique_projection_alias(
    target: &mut Vec<(Vec<PlaceProjection>, TypeId)>,
    suffix: Vec<PlaceProjection>,
    ty: TypeId,
) {
    if !target
        .iter()
        .any(|(existing_suffix, existing_ty)| existing_suffix == &suffix && *existing_ty == ty)
    {
        target.push((suffix, ty));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(name: &str) -> Place {
        Place::local(name.into(), TypeId(0))
    }

    fn field(base: &Place, index: usize) -> Place {
        let mut p = base.clone();
        p.projections.push(PlaceProjection::TupleField {
            index,
            offset_bytes: 4 * index,
        });
        p
    }

    fn group(aliases: &RawPointerAliasTable, seed: &Place) -> BTreeSet<Place> {
        let values = aliases.group_for_or_singleton(seed);
        let n = values.len();
        let result: BTreeSet<_> = values.into_iter().collect();
        assert_eq!(n, result.len());
        result
    }

    #[test]
    fn copying_a_parent_joins_its_field_aliases_and_forgets_old_target_aliases() {
        let (src, dst, other) = (local("src"), local("dst"), local("other"));
        let mut table = RawPointerAliasTable::default();
        table.copy_alias(&field(&src, 0), &local("a"));
        table.copy_alias(&field(&src, 1), &local("b"));
        table.copy_alias(&field(&dst, 0), &other);
        table.copy_alias(&src, &dst);
        let expected = BTreeSet::from([
            local("a"),
            local("b"),
            field(&src, 0),
            field(&src, 1),
            dst.clone(),
            field(&dst, 0),
            field(&dst, 1),
        ]);
        assert_eq!(group(&table, &dst), expected);
        assert_eq!(group(&table, &other), BTreeSet::from([other]));
        table.copy_alias(&src, &dst);
        assert_eq!(group(&table, &dst), expected);
    }

    #[test]
    fn moving_a_projection_keeps_siblings_and_removes_the_source() {
        let (src, dst, other) = (local("src"), local("dst"), local("other"));
        let mut table = RawPointerAliasTable::default();
        table.copy_alias(&field(&src, 0), &local("a"));
        table.copy_alias(&field(&src, 1), &other);
        table.move_alias(&field(&src, 0), &dst);
        assert_eq!(group(&table, &dst), BTreeSet::from([local("a"), dst]));
        assert_eq!(
            group(&table, &other),
            BTreeSet::from([other, field(&src, 1)])
        );
        assert!(table.groups.iter().flatten().all(|p| p != &field(&src, 0)));
    }

    #[test]
    fn copying_into_a_field_uses_the_snapshot_before_overwrite() {
        let root = local("root");
        let dst = field(&root, 0);
        let mut table = RawPointerAliasTable::default();
        table.copy_alias(&root, &dst);
        table.copy_alias(&root, &dst);
        assert_eq!(
            group(&table, &root),
            BTreeSet::from([root.clone(), dst.clone(), field(&dst, 0)])
        );
        table.move_alias(&root, &dst);
        assert!(table.groups.is_empty());
    }
}

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::ops::Range;

use super::RawPointerAliasTable;

/// 新しい集合は、それまでに同じ位置を含んでいた集合を子として保持する。
/// leader は検索時に経路を短縮し、parent は列挙順を決める直接の親を保持する。
struct Group {
    places: Range<usize>,
    parent: usize,
    leader: usize,
    distinct: usize,
    children: Vec<usize>,
}

fn root(groups: &mut [Group], mut index: usize) -> usize {
    while groups[index].leader != index {
        let parent = groups[index].leader;
        groups[index].leader = groups[parent].leader;
        index = groups[index].leader;
    }
    index
}

/// 経路ごとの別名集合を、共通の位置を持つ集合の連結成分にまとめる。
/// 新しい集合を先頭に置き、合併する既存の集合を作成順に列挙する。
/// 同じ位置が再度現れると、それ以前の出現は必ず新しい集合の下位に入る。
/// 古い位置を取り消し、最後の列挙時に各位置を一度だけ複製する。
pub(super) fn indexed(
    paths: &[RawPointerAliasTable],
    group_count: usize,
    size: usize,
) -> RawPointerAliasTable {
    let tables = paths.iter().flat_map(|path| &path.groups);
    let mut owner = BTreeMap::new();
    let mut groups = Vec::with_capacity(group_count);
    let mut members = Vec::with_capacity(size);
    for places in tables {
        if places.is_empty() {
            continue;
        }
        let id = groups.len();
        let first = members.len();
        groups.push(Group {
            places: first..first + places.len(),
            parent: id,
            leader: id,
            distinct: 0,
            children: Vec::new(),
        });
        for place in places {
            let position = members.len();
            if let Some((previous, replaced)) = owner.insert(place, (id, position)) {
                // 一つの入力集合内に重複があるときは、その出現順と個数を直接統合で保存する。
                if previous == id {
                    return RawPointerAliasTable::merge_paths_direct(paths);
                }
                let existing = root(&mut groups, previous);
                groups[existing].parent = id;
                groups[existing].leader = id;
                members[replaced] = None;
            } else {
                groups[id].distinct += 1;
            }
            members.push(Some(place));
        }
    }

    drop(owner);
    // 親は必ず子より後に作成される。作成順に子を登録すれば、
    // 位置の比較や子の並べ替えを行わずに列挙順と要素数を確定できる。
    for child in 0..groups.len() {
        let parent = groups[child].parent;
        if child != parent {
            groups[parent].children.push(child);
            groups[parent].distinct += groups[child].distinct;
        }
    }
    let mut out = RawPointerAliasTable::default();
    let mut stack = Vec::new();
    for (id, group) in groups.iter().enumerate() {
        if group.parent != id {
            continue;
        }
        let mut places = Vec::with_capacity(group.distinct);
        stack.push(id);
        while let Some(index) = stack.pop() {
            let current = &groups[index];
            for &place in members[current.places.clone()].iter().flatten() {
                places.push(place.clone());
            }
            stack.extend(current.children.iter().rev().copied());
        }
        debug_assert_eq!(places.len(), group.distinct);
        out.groups.push(places);
    }
    out
}

#[cfg(test)]
#[path = "effect_pointer_alias_merge_tests.rs"]
mod tests;

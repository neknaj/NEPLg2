use alloc::vec;
use alloc::vec::Vec;

use super::RawPointerAliasTable;
use crate::resource::model::{Place, PlaceProjection, ResourceId};
use crate::types::TypeId;

fn local(index: usize) -> Place {
    Place::temporary(ResourceId(index), TypeId(0))
}

fn table(groups: &[&[usize]]) -> RawPointerAliasTable {
    RawPointerAliasTable {
        groups: groups
            .iter()
            .map(|group| group.iter().copied().map(local).collect())
            .collect(),
    }
}

fn assert_same(paths: &[RawPointerAliasTable]) {
    let direct = RawPointerAliasTable::merge_paths_direct(paths);
    let groups = paths.iter().flat_map(|path| &path.groups);
    let count = groups.clone().count();
    let size = groups.map(Vec::len).sum();
    assert_eq!(super::indexed(paths, count, size).groups, direct.groups);
    assert_eq!(
        RawPointerAliasTable::merge_paths(paths).groups,
        direct.groups
    );
}

#[test]
fn empty_groups_and_overlaps_in_the_first_path_are_normalized() {
    let overlapping = table(&[&[], &[0, 1], &[2, 3], &[3, 1], &[]]);
    assert_same(&[table(&[&[], &[]])]);
    assert_same(core::slice::from_ref(&overlapping));
    assert_same(&[overlapping, table(&[&[0, 4], &[], &[5, 6]])]);
    assert_same(&[table(&[&[1, 0, 1], &[3, 4], &[1, 2, 0], &[3, 1, 2, 1]])]);
}

#[test]
fn direct_and_indexed_paths_agree_at_the_size_boundaries() {
    for total in [7, 8, 9, 31, 32, 33, 64] {
        let left: Vec<_> = (0..total / 2).collect();
        let right: Vec<_> = (0..total - total / 2).rev().collect();
        let disjoint: Vec<_> = (left.len()..total).collect();
        assert_same(&[table(&[&left, &right])]);
        assert_same(&[table(&[&left]), table(&[&disjoint])]);
        assert_same(&[table(&[&left[..1], &left[1..], &right])]);
    }
}

#[test]
fn paths_can_bridge_multiple_disjoint_groups_without_changing_order() {
    let first = table(&[&[0, 1], &[2, 3], &[4, 5], &[6, 7]]);
    let second = table(&[&[2, 1], &[3, 4]]);
    let third = table(&[&[0, 5], &[7, 8]]);
    assert_same(&[]);
    assert_same(core::slice::from_ref(&first));
    assert_same(&[first.clone(), first.clone()]);
    assert_same(&[first, second, third]);
}

fn partition(mut code: usize, reverse: bool) -> RawPointerAliasTable {
    let x = local(0);
    let mut places = [
        x.clone(),
        x.clone().with_projection(
            PlaceProjection::Field {
                index: 0,
                offset_bytes: 0,
            },
            TypeId(1),
        ),
        x.clone().with_projection(
            PlaceProjection::Field {
                index: 0,
                offset_bytes: 0,
            },
            TypeId(2),
        ),
        x.with_projection(
            PlaceProjection::EnumPayload {
                variant: "Some".into(),
            },
            TypeId(1),
        ),
    ];
    if reverse {
        places.reverse();
    }
    let mut groups = vec![Vec::new(), Vec::new()];
    for place in places {
        let group = code % 3;
        if group != 0 {
            groups[group - 1].push(place);
        }
        code /= 3;
    }
    groups.retain(|group| !group.is_empty());
    RawPointerAliasTable { groups }
}

#[test]
fn every_pair_of_small_partitions_matches_ordered_union() {
    // 各位置を不在・集合 1・集合 2 のいずれかに割り当て、左右で列挙順を変える。
    for left in 0..3usize.pow(4) {
        for right in 0..3usize.pow(4) {
            assert_same(&[partition(left, false), partition(right, true)]);
        }
    }
}

#[test]
fn long_overlap_chain_uses_an_explicit_stack() {
    let n = 8192;
    let paths: Vec<_> = (0..n).map(|i| table(&[&[i, i + 1]])).collect();
    let result = RawPointerAliasTable::merge_paths(&paths);
    let expected = [n - 1, n]
        .into_iter()
        .chain((0..n - 1).rev())
        .map(local)
        .collect::<Vec<_>>();
    assert_eq!(result.groups, vec![expected]);
}

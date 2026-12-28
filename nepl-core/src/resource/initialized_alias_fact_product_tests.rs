use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;

use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_relation_op::{relation_implication, relation_reverse};
use super::model::{Place, PlaceProjection, ResourceI32RelationOp as Op, ResourceId};
use crate::types::TypeCtx;

type Differences = BTreeSet<(Place, Place, Place)>;
type Relations = BTreeSet<(Place, Op, Place)>;

fn differences(aliases: &RawCellAddressAliases) -> Differences {
    let mut out = Differences::new();
    for fact in &aliases.i32_differences.facts {
        let [left, right, results] = &fact.operands;
        for a in left {
            for b in right {
                for d in results {
                    assert_ne!(a, d);
                    assert_ne!(b, d);
                    out.insert((a.clone(), b.clone(), d.clone()));
                }
            }
        }
    }
    out
}

fn relations(aliases: &RawCellAddressAliases) -> Relations {
    let mut out = Relations::new();
    for fact in &aliases.i32_relations.relations {
        let [left, right] = &fact.operands;
        for a in left {
            for b in right {
                out.insert((a.clone(), fact.op, b.clone()));
            }
        }
    }
    out
}

#[test]
fn range_facts_retain_all_combinations_without_storing_each_one() {
    let ty = TypeCtx::new().i32();
    let end = Place::local("end".into(), ty);
    let start = Place::local("start".into(), ty);
    let total = Place::local("total".into(), ty);
    let len = Place::local("byte_len".into(), ty);
    let temp = |id| Place::temporary(ResourceId(id), ty);
    let mut aliases = RawCellAddressAliases::default();
    let mut group = |root: &Place, ids: &[usize]| {
        let mut places = vec![root.clone()];
        for &id in ids {
            let p = temp(id);
            aliases.copy_alias_if_tracked(root, &p);
            places.push(p);
        }
        places
    };
    let ends = group(&end, &[5, 8, 23, 33, 39]);
    let mut starts = group(&start, &[2, 6, 20, 32, 40]);
    let mut totals = group(&total, &[9, 10, 19, 22]);
    aliases.add_i32_relation(&end, Op::Ge, &start);
    aliases.add_i32_relation(&end, Op::Le, &total);
    aliases.add_i32_relation(&start, Op::Ne, &end);
    aliases.add_i32_difference(&end, &start, &temp(41));
    aliases.copy_alias_if_tracked(&temp(41), &len);
    aliases.copy_alias_if_tracked(&len, &temp(43));
    aliases.copy_alias_if_tracked(&total, &temp(54));
    totals.push(temp(54));
    aliases.copy_alias_if_tracked(&start, &temp(56));
    starts.push(temp(56));
    aliases.copy_alias_if_tracked(&len, &temp(59));
    aliases.copy_alias_if_tracked(&len, &temp(62));

    let outputs = [temp(41), len, temp(43), temp(59), temp(62)];
    let mut expected_differences = Differences::new();
    let mut expected_relations = Relations::new();
    for a in &ends {
        for b in &starts {
            expected_relations.insert((a.clone(), Op::Ge, b.clone()));
            expected_relations.insert((b.clone(), Op::Ne, a.clone()));
            for d in &outputs {
                expected_differences.insert((a.clone(), b.clone(), d.clone()));
            }
        }
        for b in &totals {
            expected_relations.insert((a.clone(), Op::Le, b.clone()));
        }
    }
    assert_eq!(expected_differences.len(), 210);
    assert_eq!(expected_relations.len(), 120);
    assert_eq!(differences(&aliases), expected_differences);
    assert_eq!(relations(&aliases), expected_relations);
    assert_eq!(aliases.i32_differences.facts.len(), 1);
    assert_eq!(aliases.i32_relations.relations.len(), 3);

    let visits = Cell::new(0);
    let sources = aliases.i32_differences.difference_sources_for_aliases(&outputs, |p| {
        visits.set(visits.get() + 1);
        aliases.canonicalize_scalar(p)
    });
    assert_eq!(sources, vec![(end, start)]);
    assert_eq!(visits.get(), 6 + 7);
    let mut copies = 0;
    aliases.i32_differences.facts[0].copy_to(&outputs[0], &outputs, &temp(99), |_| copies += 1);
    assert_eq!(copies, 1);
}

#[test]
fn assignment_kills_only_the_old_place_and_a_branch_keeps_only_common_copies() {
    let types = TypeCtx::new();
    let local = |name: &str| Place::local(name.into(), types.i32());
    let [a, b, d, saved_a, saved_b, saved_d, replacement] =
        ["a", "b", "d", "old_a", "old_b", "old_d", "other"].map(local);
    let mut base = RawCellAddressAliases::default();
    base.add_i32_difference(&a, &b, &d);
    base.add_i32_relation(&a, Op::Gt, &b);
    base.copy_alias_if_tracked(&a, &saved_a);
    base.copy_alias_if_tracked(&b, &saved_b);
    base.copy_alias_if_tracked(&d, &saved_d);

    let mut left = base.clone();
    left.prepare_i32_assignment(&replacement, &a, &types);
    left.copy_alias_if_tracked(&replacement, &a);
    assert_eq!(left.i32_relation_truth(&a, Op::Gt, &b), None);
    assert_eq!(left.i32_relation_truth(&saved_a, Op::Gt, &b), Some(true));
    assert_eq!(differences(&left).len(), 4);
    assert!(differences(&left).iter().all(|(x, _, _)| x == &saved_a));

    let mut right = base;
    for place in [&b, &d] {
        right.prepare_i32_assignment(&replacement, place, &types);
        right.copy_alias_if_tracked(&replacement, place);
    }
    for paths in [[&left, &right], [&right, &left]] {
        let merged = RawCellAddressAliases::merge_initialized_path_refs(&paths);
        assert_eq!(
            differences(&merged),
            Differences::from([(saved_a.clone(), saved_b.clone(), saved_d.clone())])
        );
        assert_eq!(
            relations(&merged),
            Relations::from([(saved_a.clone(), Op::Gt, saved_b.clone())])
        );
        assert!(merged.i32_difference_sources(&d).is_empty());
        assert_eq!(merged.i32_relation_truth(&a, Op::Gt, &saved_b), None);
    }
}

#[test]
fn independent_comparisons_keep_the_first_proven_bound_on_both_sides_of_a_copy() {
    let ty = TypeCtx::new().i32();
    let [y, x, z, a, copy] = ["y", "x", "z", "a", "copy"].map(|p| Place::local(p.into(), ty));
    for reversed in [false, true] {
        let mut aliases = RawCellAddressAliases::default();
        aliases.add_i32_relation(&y, Op::Lt, &x);
        if reversed {
            aliases.add_i32_relation(&a, Op::Gt, &z);
        } else {
            aliases.add_i32_relation(&z, Op::Lt, &a);
        }
        aliases.add_i32_relation(&z, Op::Lt, &x);
        let expected = vec![a.clone(), x.clone()];
        assert_eq!(aliases.i32_strict_upper_bound_candidates(&z), expected);
        aliases.copy_alias_if_tracked(&z, &copy);
        aliases.clear(&z);
        assert_eq!(aliases.i32_strict_upper_bound_candidates(&copy), expected);
        let mut other = aliases.clone();
        other.add_i32_relation(&y, Op::Le, &a);
        let merged = RawCellAddressAliases::merge_path_refs(&[&other, &aliases]);
        assert_eq!(merged.i32_strict_upper_bound_candidates(&copy), expected);
    }
}

#[test]
fn independent_subtractions_keep_the_first_origin_for_the_same_result() {
    let ty = TypeCtx::new().i32();
    let [a, b, x, y, first, second, copy] =
        ["a", "b", "x", "y", "first", "second", "copy"].map(|p| Place::local(p.into(), ty));
    let mut aliases = RawCellAddressAliases::default();
    aliases.add_i32_difference(&a, &x, &first);
    aliases.add_i32_difference(&b, &y, &second);
    aliases.add_i32_difference(&a, &x, &second);
    let expected = vec![(b, y), (a, x)];
    assert_eq!(aliases.i32_difference_sources(&second), expected);
    aliases.copy_alias_if_tracked(&second, &copy);
    aliases.clear(&second);
    assert_eq!(aliases.i32_difference_sources(&copy), expected);
}

#[test]
fn merging_different_partitions_does_not_create_cross_pairs() {
    let ty = TypeCtx::new().i32();
    let [a, b, x, y, d, e] = [1, 2, 3, 4, 5, 6].map(|id| Place::temporary(ResourceId(id), ty));
    let mut diagonal = RawCellAddressAliases::default();
    diagonal.add_i32_difference(&a, &x, &d);
    diagonal.add_i32_difference(&b, &y, &e);
    diagonal.add_i32_relation(&a, Op::Lt, &x);
    diagonal.add_i32_relation(&b, Op::Lt, &y);
    assert_eq!(relations(&diagonal).len(), 2);
    assert_eq!(differences(&diagonal).len(), 2);

    let mut all = RawCellAddressAliases::default();
    for result in [&d, &e] {
        all.i32_differences.add_difference(vec![a.clone(), b.clone()], vec![x.clone(), y.clone()], result);
    }
    all.i32_relations.add_relation(vec![a.clone(), b.clone()], Op::Lt, vec![x.clone(), y.clone()]);
    for paths in [[&all, &diagonal], [&diagonal, &all]] {
        let merged = RawCellAddressAliases::merge_path_refs(&paths);
        assert_eq!(differences(&merged), differences(&diagonal));
        assert_eq!(relations(&merged), relations(&diagonal));
        assert_eq!(merged.i32_relation_truth(&a, Op::Lt, &y), None);
    }
}

#[test]
fn moving_an_aggregate_replaces_all_its_projections_in_the_same_tuple() {
    let ty = TypeCtx::new().i32();
    let [source, target, a, b, d] = [1, 2, 3, 4, 5].map(|id| Place::temporary(ResourceId(id), ty));
    let field = |p: &Place, index| {
        p.clone().with_projection(PlaceProjection::Field { index, offset_bytes: 4 * index }, ty)
    };
    let mut aliases = RawCellAddressAliases::default();
    for result in [field(&source, 2), d.clone()] {
        aliases.i32_differences.add_difference(
            vec![field(&source, 0), a.clone()],
            vec![field(&source, 1), b.clone()],
            &result,
        );
    }
    aliases.i32_relations.add_relation(
        vec![field(&source, 0), a.clone()],
        Op::Ge,
        vec![field(&source, 1), b.clone()],
    );
    aliases.move_owner_aliases(&source, &target);
    let mut expected = Differences::new();
    for x in [field(&target, 0), a.clone()] {
        for y in [field(&target, 1), b.clone()] {
            for z in [field(&target, 2), d.clone()] {
                expected.insert((x.clone(), y.clone(), z));
            }
        }
    }
    assert_eq!(differences(&aliases), expected);
    assert_eq!(relations(&aliases).len(), 4);
    assert!(relations(&aliases).iter().all(|(x, _, y)| {
        x.root != source.root && y.root != source.root
    }));
}

#[test]
fn both_orientations_agree_with_the_individual_comparisons_even_if_aliases_overlap() {
    let ty = TypeCtx::new().i32();
    let places = [1, 2, 3, 4].map(|id| Place::temporary(ResourceId(id), ty));
    let mut aliases = RawCellAddressAliases::default();
    aliases.i32_relations.add_relation(places[..2].to_vec(), Op::Lt, places[2..].to_vec());
    let subset = |bits: usize| {
        places
            .iter()
            .enumerate()
            .filter(|(i, _)| bits & (1usize << *i) != 0)
            .map(|(_, p)| p.clone())
            .collect::<Vec<_>>()
    };
    for left in (0..16).map(subset) {
        for right in (0..16).map(subset) {
            for op in [Op::Eq, Op::Ne, Op::Lt, Op::Le, Op::Ge, Op::Gt] {
                let mut truth = BTreeSet::new();
                for a in &places[..2] {
                    for b in &places[2..] {
                        let known = if left.contains(a) && right.contains(b) {
                            Op::Lt
                        } else if left.contains(b) && right.contains(a) {
                            relation_reverse(Op::Lt)
                        } else {
                            continue;
                        };
                        if let Some(value) = relation_implication(known, op) {
                            truth.insert(value);
                        }
                    }
                }
                let expected = if truth.len() == 1 { truth.first().copied() } else { None };
                assert_eq!(
                    aliases.i32_relations.relation_truth_for_aliases(&left, op, &right),
                    expected
                );
            }
        }
    }
}

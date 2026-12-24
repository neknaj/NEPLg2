use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_rank::prefer_stable_canonical;
use super::initialized_alias_utils::groups_overlap;
use super::model::Place;
use super::place_utils::{
    place_suffix_after_prefix, place_with_suffix, push_unique_place, replace_place_prefix,
};

/// 二つのアドレスがすべての経路で同じ領域を指すときに限り、同じ組に分類する。
/// 正規化で選ぶ代表は経路ごとに異なってよい。
pub(super) fn common_groups(
    groups: &[Vec<Place>],
    paths: &[&RawCellAddressAliases],
) -> Vec<Vec<Place>> {
    let mut out = Vec::new();
    for group in groups {
        if group.len() < 2 {
            out.push(group.clone());
            continue;
        }
        let mut by_path = BTreeMap::new();
        for place in group {
            let identity = paths
                .iter()
                .map(|path| path.canonicalize(place))
                .collect::<Vec<_>>();
            let index = *by_path.entry(identity).or_insert_with(|| {
                out.push(Vec::new());
                out.len() - 1
            });
            out[index].push(place.clone());
        }
    }
    for group in &mut out {
        prefer_stable_canonical(group);
    }
    out
}

pub(super) fn clear(groups: &mut Vec<Vec<Place>>, place: &Place) {
    for group in groups.iter_mut() {
        group.retain(|existing| place_suffix_after_prefix(existing, place).is_none());
    }
    groups.retain(|group| !group.is_empty());
}

pub(super) fn aliases_for(groups: &[Vec<Place>], place: &Place) -> Vec<Place> {
    let mut out = Vec::new();
    for group in groups {
        for alias in group {
            if let Some(suffix) = place_suffix_after_prefix(place, alias) {
                for group_alias in group {
                    push_unique_place(&mut out, &place_with_suffix(group_alias, &suffix, place.ty));
                }
                break;
            }
        }
    }
    if out.is_empty() {
        out.push(place.clone());
    }
    out
}

pub(super) fn groups_with_replaced_prefix(
    groups: &[Vec<Place>],
    source: &Place,
    target: &Place,
) -> Vec<Vec<Place>> {
    let mut out = Vec::new();
    for group in groups {
        let mut mapped = Vec::new();
        let mut replaces_group_member = false;
        for place in group {
            if let Some(replacement) = replace_place_prefix(place, source, target) {
                push_unique_place(&mut mapped, &replacement);
                replaces_group_member = true;
            }
        }
        if mapped.is_empty() {
            for alias in group {
                if let Some(suffix) = place_suffix_after_prefix(source, alias) {
                    for group_alias in group {
                        push_unique_place(
                            &mut mapped,
                            &place_with_suffix(group_alias, &suffix, source.ty),
                        );
                    }
                    push_unique_place(&mut mapped, target);
                    break;
                }
            }
        }
        if mapped.is_empty() {
            continue;
        }

        if !replaces_group_member {
            out.push(mapped);
            continue;
        }

        let mut merged: Vec<Place> = group
            .iter()
            .filter(|place| place_suffix_after_prefix(place, target).is_none())
            .cloned()
            .collect();
        for place in &mapped {
            push_unique_place(&mut merged, place);
        }
        out.push(merged);
    }

    out
}

pub(super) fn union_group(groups: &mut Vec<Vec<Place>>, group: &[Place]) {
    let mut merged = Vec::new();
    let mut retained = Vec::new();
    for existing in groups.drain(..) {
        if groups_overlap(&existing, group) {
            for place in &existing {
                push_unique_place(&mut merged, place);
            }
        } else {
            retained.push(existing);
        }
    }
    for place in group {
        push_unique_place(&mut merged, place);
    }
    if !merged.is_empty() {
        prefer_stable_canonical(&mut merged);
        retained.push(merged);
    }
    *groups = retained;
}

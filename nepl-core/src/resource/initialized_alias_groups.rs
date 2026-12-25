use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_rank::prefer_stable_canonical;
use super::initialized_alias_utils::groups_overlap;
use super::model::Place;
use super::place_utils::{place_with_suffix, push_unique_place, replace_place_prefix};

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
                .map(|path| {
                    // 同じアドレスを指す仮引数と戻り値が、別々の TypeId を持つ場合がある。
                    // 位置だけを比較し、各 Place の型は読み書きの検査に残す。
                    let canonical = path.canonicalize(place);
                    (canonical.root, canonical.projections)
                })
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
        group.retain(|existing| existing.suffix_after(place).is_none());
    }
    groups.retain(|group| !group.is_empty());
}

pub(super) fn aliases_for(groups: &[Vec<Place>], place: &Place) -> Vec<Place> {
    let mut out = Vec::new();
    extend_aliases(&mut out, groups, place);
    if out.is_empty() {
        out.push(place.clone());
    }
    out
}

/// 各組で最初に一致した経路を基準に、同じ部分を指す経路を列挙する。
pub(super) fn extend_aliases(out: &mut Vec<Place>, groups: &[Vec<Place>], place: &Place) {
    for group in groups {
        extend_group(out, group, place);
    }
}

fn extend_group(out: &mut Vec<Place>, group: &[Place], place: &Place) {
    if let Some(suffix) = group.iter().find_map(|alias| place.suffix_after(alias)) {
        for alias in group {
            let candidate = place_with_suffix(alias, suffix, place.ty);
            if !out.contains(&candidate) {
                out.push(candidate);
            }
        }
    }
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
            extend_group(&mut mapped, group, source);
            if !mapped.is_empty() {
                push_unique_place(&mut mapped, target);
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
            .filter(|place| place.suffix_after(target).is_none())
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
    groups.retain_mut(|existing| {
        if !groups_overlap(existing, group) {
            return true;
        }
        for place in existing.drain(..) {
            if !merged.contains(&place) {
                merged.push(place);
            }
        }
        false
    });
    for place in group {
        push_unique_place(&mut merged, place);
    }
    if !merged.is_empty() {
        prefer_stable_canonical(&mut merged);
        groups.push(merged);
    }
}

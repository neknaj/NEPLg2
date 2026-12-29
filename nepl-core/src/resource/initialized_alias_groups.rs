use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use super::initialized_alias::RawCellAddressAliases;
use super::initialized_alias_rank::{
    owner_alias_place_has_raw_projection, prefer_stable_canonical,
};
use super::initialized_alias_utils::groups_overlap;
use super::model::{Place, PlaceProjection};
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
        append_projection(out, group, suffix, place.ty);
    }
}

fn append_projection(
    out: &mut Vec<Place>,
    group: &[Place],
    suffix: &[PlaceProjection],
    ty: crate::types::TypeId,
) {
    // 同じ型の異なる位置へ共通の接尾辞を付けても、位置は互いに異なる。
    // 型をそろえると同じ位置になる組と、既存の出力との重複は個別に確認する。
    if out.is_empty() && group.iter().all(|alias| alias.ty == ty) {
        if suffix.is_empty() {
            out.extend_from_slice(group);
        } else {
            out.extend(group.iter().map(|alias| place_with_suffix(alias, suffix, ty)));
        }
        return;
    }
    for alias in group {
        if suffix.is_empty() && ty == alias.ty {
            push_unique_place(out, alias);
        } else {
            let candidate = place_with_suffix(alias, suffix, ty);
            if !out.contains(&candidate) {
                out.push(candidate);
            }
        }
    }
}

/// 値の供給元を逆引きすると、同じ組の複数の経路に到達する。
/// 組、射影の接尾辞、終点の型が一致する場合だけ、最初の展開結果を使う。
pub(super) fn aliases_with_origins(
    groups: &[Vec<Place>],
    place: &Place,
    mut sources: impl Iterator<Item = Place>,
) -> Vec<Place> {
    let Some(first) = sources.next() else {
        return aliases_for(groups, place);
    };
    let mut out = Vec::new();
    let mut expanded = Vec::new();
    let mut extend = |source: &Place, initial: bool| {
        if !initial {
            push_unique_place(&mut out, source);
        }
        for (index, group) in groups.iter().enumerate() {
            let Some(suffix) = group.iter().find_map(|alias| source.suffix_after(alias)) else {
                continue;
            };
            if expanded.iter().any(|(prior, ty, path)| {
                *prior == index && *ty == source.ty && path == suffix
            }) {
                continue;
            }
            expanded.push((index, source.ty, suffix.to_vec()));
            append_projection(&mut out, group, suffix, source.ty);
        }
        if out.is_empty() {
            out.push(source.clone());
        }
    };
    extend(place, true);
    for source in core::iter::once(first).chain(sources) {
        extend(&source, false);
    }
    out
}

pub(super) fn groups_with_replaced_prefix(
    groups: &[Vec<Place>],
    source: &Place,
    target: &Place,
) -> Vec<Vec<Place>> {
    groups
        .iter()
        .filter_map(|group| group_with_replaced_prefix(group, source, target))
        .collect()
}

fn fixed_field(place: &Place, base: &Place) -> bool {
    place.suffix_after(base).is_some_and(|path| {
        !path.is_empty()
            && path.iter().all(|step| {
                matches!(
                    step,
                    PlaceProjection::Field { .. }
                        | PlaceProjection::TupleField { .. }
                        | PlaceProjection::EnumPayload { .. }
                )
            })
    })
}

fn group_with_replaced_prefix(
    group: &[Place],
    source: &Place,
    target: &Place,
) -> Option<Vec<Place>> {
    let mut mapped = Vec::new();
    for place in group {
        if let Some(replacement) = replace_place_prefix(place, source, target) {
            // 空でない固定射影の接尾辞と終点の型は置換後も変わらない。
            // 根の型や変位内の変数を置換したときだけ異なる位置が一致し得る。
            if fixed_field(place, source) {
                mapped.push(replacement);
            } else {
                push_unique_place(&mut mapped, &replacement);
            }
        }
    }
    if mapped.is_empty() {
        extend_group(&mut mapped, group, source);
        if mapped.is_empty() {
            return None;
        }
        push_unique_place(&mut mapped, target);
        return Some(mapped);
    }
    // 置換先を除いた後の組と、置換先を起点とする組は交わらない。
    let mut merged: Vec<Place> = group
        .iter()
        .filter(|place| place.suffix_after(target).is_none())
        .cloned()
        .collect();
    merged.extend(mapped);
    Some(merged)
}

/// 所有者の移動では、後から変位を加えて読むフィールドの供給元も追跡する。
/// 置換前の各位置は高々一つの確定した組に属する。候補がその組を越える場合に
/// 限り、固定射影を条件付きの対応として引き継ぐ。
pub(super) fn owner_groups(
    groups: &[Vec<Place>],
    source: &Place,
    target: &Place,
    definite: Option<&[Vec<Place>]>,
) -> Vec<Vec<Place>> {
    let mut out = Vec::new();
    let mut membership: Option<BTreeMap<&Place, usize>> = None;
    for group in groups {
        let Some(mapped) = group_with_replaced_prefix(group, source, target) else {
            continue;
        };
        if mapped
            .iter()
            .any(|p| owner_alias_place_has_raw_projection(p, target))
        {
            out.push(mapped);
            continue;
        }
        let Some(known) = definite else { continue };
        let Some(field) = group.iter().find(|p| fixed_field(p, source)) else {
            continue;
        };
        // 置換先にだけ属する位置は上書きで失効する。
        let mut others = group
            .iter()
            .filter(|p| {
                *p != field
                    && (p.suffix_after(target).is_none() || p.suffix_after(source).is_some())
            })
            .peekable();
        if others.peek().is_none() {
            continue;
        }
        let index = membership.get_or_insert_with(|| {
            known
                .iter()
                .enumerate()
                .filter(|(_, group)| group.iter().any(|p| fixed_field(p, source)))
                .flat_map(|(i, group)| group.iter().map(move |p| (p, i)))
                .collect()
        });
        if index
            .get(field)
            .is_none_or(|id| others.any(|p| index.get(p) != Some(id)))
        {
            out.push(mapped);
        }
    }
    out
}

/// 各位置は既存の組のうち高々一つに属する。結合する組を元の順序で移動し、
/// 入力の先頭と一致した部分は以後の組との照合と再挿入から除く。
fn take_overlapping_groups<'a>(
    groups: &mut Vec<Vec<Place>>,
    mut remaining: &'a [Place],
) -> (Vec<Place>, &'a [Place]) {
    let mut merged = Vec::new();
    groups.retain_mut(|existing| {
        if remaining.is_empty() || !groups_overlap(existing, remaining) {
            return true;
        }
        let shared = existing
            .iter()
            .zip(remaining)
            .take_while(|(a, b)| a == b)
            .count();
        remaining = &remaining[shared..];
        if merged.is_empty() {
            merged = core::mem::take(existing);
        } else {
            merged.append(existing);
        }
        false
    });
    (merged, remaining)
}

pub(super) fn union_group(groups: &mut Vec<Vec<Place>>, group: &[Place]) {
    let (mut merged, remaining) = take_overlapping_groups(groups, group);
    for place in remaining {
        push_unique_place(&mut merged, place);
    }
    if !merged.is_empty() {
        prefer_stable_canonical(&mut merged);
        groups.push(merged);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::model::ResourceId;
    use crate::types::TypeId;

    fn temp(i: usize) -> Place {
        Place::temporary(ResourceId(i), TypeId(0))
    }

    #[test]
    fn owner_transfer_preserves_only_the_conditional_field_in_many_groups() {
        let field = |base, index| {
            temp(base).with_projection(
                PlaceProjection::Field {
                    index,
                    offset_bytes: 4 * index,
                },
                TypeId(1),
            )
        };
        let definite = (0..256)
            .map(|i| Vec::from([field(0, i), field(1, i)]))
            .collect::<Vec<_>>();
        let mut possible = definite.clone();
        possible[31].reverse();
        possible[64].push(field(2, 64));
        possible[127].push(field(3, 127));
        let transferred = owner_groups(&possible, &temp(0), &temp(2), Some(&definite));
        assert_eq!(transferred.len(), 1);
        assert_eq!(
            transferred[0],
            [field(0, 127), field(1, 127), field(3, 127), field(2, 127)]
        );
    }

    #[test]
    fn owner_transfer_distinguishes_typed_fields_and_excludes_whole_values() {
        let field = |base| {
            temp(base).with_projection(
                PlaceProjection::TupleField {
                    index: 0,
                    offset_bytes: 0,
                },
                TypeId(1),
            )
        };
        let mut other_type = field(1);
        other_type.ty = TypeId(2);
        let definite = [Vec::from([field(0), field(1)])];
        let possible = [
            Vec::from([temp(0), temp(4)]),
            Vec::from([field(0), field(1), other_type.clone()]),
        ];
        let transferred = owner_groups(&possible, &temp(0), &temp(2), Some(&definite));
        assert_eq!(transferred.len(), 1);
        assert_eq!(transferred[0], [field(0), field(1), other_type, field(2)]);
    }

    #[test]
    fn copying_a_projected_alias_rechecks_only_the_new_member() {
        let field = |i| place_with_suffix(&temp(i), &[PlaceProjection::Deref], TypeId(1));
        let members = (0..128).map(field).collect::<Vec<_>>();
        let mut groups = Vec::from([members.clone(), Vec::from([temp(500)])]);
        let copied = groups_with_replaced_prefix(&groups, &temp(7), &temp(128));
        assert_eq!(copied.len(), 1);
        let (moved, remaining) = take_overlapping_groups(&mut groups, &copied[0]);
        assert_eq!(moved, members);
        assert_eq!(remaining, &[field(128)]);
        assert_eq!(groups, [Vec::from([temp(500)])]);
    }

    #[test]
    fn projected_groups_merge_duplicate_positions_after_type_conversion() {
        let group = (0..128).map(temp).collect::<Vec<_>>();
        for suffix in [&[][..], &[PlaceProjection::Deref]] {
            let mut out = Vec::new();
            append_projection(&mut out, &group, suffix, TypeId(0));
            let expected = group
                .iter()
                .map(|p| place_with_suffix(p, suffix, TypeId(0)))
                .collect::<Vec<_>>();
            assert_eq!(out, expected);
            append_projection(&mut out, &group, suffix, TypeId(0));
            assert_eq!(out, expected);

            let same_location = [temp(0), Place::temporary(ResourceId(0), TypeId(1))];
            let mut converted = Vec::new();
            append_projection(&mut converted, &same_location, suffix, TypeId(0));
            assert_eq!(converted, expected[..1]);
        }
    }

    #[test]
    fn bridging_disjoint_groups_preserves_member_order_and_type_identity() {
        let other_type = Place::temporary(ResourceId(0), TypeId(1));
        let mut groups = Vec::from([
            Vec::from([temp(0), temp(1)]),
            Vec::from([other_type.clone()]),
            Vec::from([temp(2), temp(3)]),
        ]);
        union_group(&mut groups, &[temp(0), temp(3), temp(0), temp(4), temp(4)]);
        assert_eq!(
            groups,
            [
                Vec::from([other_type]),
                Vec::from([temp(0), temp(1), temp(2), temp(3), temp(4)]),
            ]
        );
    }
}

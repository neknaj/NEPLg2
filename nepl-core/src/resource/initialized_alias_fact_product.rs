use alloc::vec::Vec;

use super::model::Place;
use super::place_utils::{push_unique_place, replace_place_prefix};

/// 一つの記録は各位置にある Place の直積を表す。各組は独立に証明されており、
/// 同じ位置を共有する値同士が常に等しいとは仮定しない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FactProduct<Op, const N: usize> {
    pub(super) op: Op,
    pub(super) operands: [Vec<Place>; N],
}

impl<Op: Copy + Eq, const N: usize> FactProduct<Op, N> {
    /// 独立な計算と比較は記録順を保つ。特に複数の上限のうち最初に
    /// 証明した上限を要約に採用する処理では、同じ端点だけで統合できない。
    pub(super) fn record(self, rows: &mut Vec<Self>) {
        if self.operands.iter().any(Vec::is_empty) {
            return;
        }
        if rows.iter().any(|known| {
            self.op == known.op
                && self.operands.iter().zip(&known.operands).all(|(incoming, existing)| {
                    incoming.iter().all(|place| existing.contains(place))
                })
        }) {
            return;
        }
        rows.push(self);
    }

    /// 二つ以上の位置を同時に拡張すると、元のどちらにもない組が生じる。
    /// 他の位置がすべて一致する場合だけ一つの記録に統合する。
    pub(super) fn insert(mut self, rows: &mut Vec<Self>) {
        if self.operands.iter().any(Vec::is_empty) {
            return;
        }
        'row: for index in 0..rows.len() {
            let existing = &rows[index];
            if self.op != existing.op {
                continue;
            }
            let mut extra = None;
            for i in 0..N {
                let known = &existing.operands[i];
                let incoming = &self.operands[i];
                if known == incoming {
                    continue;
                }
                if extra.is_some() {
                    continue 'row;
                }
                extra = Some(i);
            }
            if let Some(i) = extra {
                // 転送先を含む別の記録を追い越すと、転送先から見た候補の順序が逆転する。
                if self.operands[i].iter().any(|p| {
                    !existing.operands[i].contains(p)
                        && rows[index + 1..]
                            .iter()
                            .any(|row| row.operands.iter().any(|places| places.contains(p)))
                }) {
                    continue;
                }
                let existing = &mut rows[index];
                for place in self.operands[i].drain(..) {
                    if !existing.operands[i].contains(&place) {
                        existing.operands[i].push(place);
                    }
                }
            }
            return;
        }
        rows.push(self);
    }

    pub(super) fn clear_prefix(rows: &mut Vec<Self>, prefix: &Place) {
        rows.retain_mut(|row| {
            row.operands.iter_mut().all(|places| {
                places.retain(|place| place.suffix_after(prefix).is_none());
                !places.is_empty()
            })
        });
    }

    /// 分岐ごとに異なる位置で集合を分割できるため、記録単位の一致では
    /// 共通の組を失う。積同士の共通部分は各位置の共通部分の積になる。
    pub(super) fn common<'a>(mut paths: impl Iterator<Item = &'a [Self]>) -> Vec<Self>
    where
        Op: 'a,
    {
        let Some(first) = paths.next() else {
            return Vec::new();
        };
        let mut common = first.to_vec();
        for path in paths {
            if common.is_empty() || path.is_empty() {
                return Vec::new();
            }
            if common == path {
                continue;
            }
            let prefix = common.iter().zip(path).take_while(|(a, b)| a == b).count();
            let mut next = Vec::with_capacity(common.len());
            let mut remaining = common.into_iter();
            next.extend(remaining.by_ref().take(prefix));
            let rest = &path[prefix..];
            for a in remaining {
                if rest.contains(&a) {
                    a.record(&mut next);
                    continue;
                }
                for b in rest {
                    if a.op != b.op {
                        continue;
                    }
                    if !a.operands[0].iter().any(|p| b.operands[0].contains(p)) {
                        continue;
                    }
                    let mut operands = core::array::from_fn(|_| Vec::new());
                    for (i, places) in operands.iter_mut().enumerate() {
                        places.extend(
                            a.operands[i].iter().filter(|p| b.operands[i].contains(p)).cloned(),
                        );
                        if places.is_empty() {
                            break;
                        }
                    }
                    Self { op: a.op, operands }.record(&mut next);
                }
            }
            common = next;
        }
        common
    }

    /// 各起点について、その起点に属する射影を一度に置き換える。
    /// 通常のスカラーのコピーでは、同じ位置の別名から得る組はすべて同じになる。
    pub(super) fn copy_to(
        &self,
        source: &Place,
        aliases: &[Place],
        target: &Place,
        mut emit: impl FnMut(Self),
    ) {
        let mut copied = [false; N];
        for prefix in core::iter::once(source).chain(aliases.iter().filter(|p| *p != source)) {
            let mut changed = [false; N];
            let mut projected = false;
            for (i, places) in self.operands.iter().enumerate() {
                for place in places {
                    if let Some(suffix) = place.suffix_after(prefix) {
                        changed[i] = true;
                        projected |= !suffix.is_empty();
                    }
                }
            }
            let Some(first) = changed.iter().position(|&matched| matched) else {
                continue;
            };
            if !projected && !changed[first + 1..].contains(&true) {
                if !copied[first] {
                    copied[first] = true;
                    let operands = core::array::from_fn(|i| {
                        if i == first {
                            alloc::vec![target.clone()]
                        } else {
                            self.operands[i].clone()
                        }
                    });
                    emit(Self { op: self.op, operands });
                }
                continue;
            }

            // 複数の位置を含む構造体は、最初に置換される位置で互いに素な積に分ける。
            // その前の位置は未置換に限定し、後続の位置では該当する射影をすべて置換する。
            for pivot in first..N {
                if !changed[pivot] {
                    continue;
                }
                let operands = core::array::from_fn(|i| {
                    let mut out = Vec::new();
                    for place in &self.operands[i] {
                        if place.suffix_after(prefix).is_none() {
                            if i != pivot {
                                push_unique_place(&mut out, place);
                            }
                        } else if i >= pivot {
                            if let Some(p) = replace_place_prefix(place, prefix, target) {
                                push_unique_place(&mut out, &p);
                            }
                        }
                    }
                    out
                });
                if !operands.iter().any(Vec::is_empty) {
                    emit(Self { op: self.op, operands });
                }
            }
        }
    }
}

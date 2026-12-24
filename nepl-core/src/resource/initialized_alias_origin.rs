extern crate alloc;

use alloc::vec::Vec;

use super::model::{Place, PlaceRoot};
use super::place_utils::{place_suffix_after_prefix, place_with_suffix};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct RawValueOrigins {
    origins: Vec<ValueOrigin>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ValueOrigin {
    place: Place,
    origin: Place,
}

impl RawValueOrigins {
    pub(super) fn record_view_origin(&mut self, source: &Place, target: &Place) {
        let origin = self.origin_for(source);
        self.set(target, &origin);
    }

    pub(super) fn record_stable_origin(&mut self, place: &Place, origin: &Place) {
        if value_origin_place_is_stable(origin) {
            self.set(place, origin);
        }
    }

    pub(super) fn copy_stable_origin(&mut self, source: &Place, target: &Place) {
        let resolved_origin = self.origin_for(source);
        let origin = if value_origin_place_is_stable(source) {
            Some(source.clone())
        } else if value_origin_place_is_stable(&resolved_origin) {
            Some(resolved_origin)
        } else {
            None
        };
        if let Some(origin) = origin {
            self.set(target, &origin);
        }
    }

    /// 一時値を構造体に格納したとき、内部の各フィールドと値の供給元との対応を保つ。
    /// ポインタの参照先は構造体に含まれないため、射影の対象から除く。
    pub(super) fn copy_field_origins(&mut self, source: &Place, target: &Place) {
        use super::model::PlaceProjection;
        let fields = self
            .origins
            .iter()
            .filter_map(|entry| {
                let suffix = place_suffix_after_prefix(&entry.place, source)?;
                if suffix.is_empty()
                    || !suffix.iter().all(|step| {
                        matches!(
                            step,
                            PlaceProjection::Field { .. }
                                | PlaceProjection::TupleField { .. }
                                | PlaceProjection::EnumPayload { .. }
                        )
                    })
                {
                    return None;
                }
                let place = place_with_suffix(target, &suffix, entry.place.ty);
                Some((place, entry.origin.clone()))
            })
            .collect::<Vec<_>>();
        for (place, origin) in fields {
            self.record_stable_origin(&place, &origin);
        }
    }

    pub(super) fn origin_for(&self, place: &Place) -> Place {
        let mut current = place.clone();
        for _ in 0..=self.origins.len() {
            let Some(next) = self.step(&current) else {
                break;
            };
            if next == current {
                break;
            }
            current = next;
        }
        current
    }

    pub(super) fn origins_for(&self, place: &Place) -> Vec<Place> {
        let mut out = Vec::new();
        let mut current = place.clone();
        for _ in 0..=self.origins.len() {
            let Some(next) = self.step(&current) else {
                break;
            };
            if next == current || out.iter().any(|existing| existing == &next) {
                break;
            }
            out.push(next.clone());
            current = next;
        }
        out
    }

    pub(super) fn places_with_origin(&self, origin: &Place) -> Vec<Place> {
        let mut out = Vec::new();
        for value_origin in &self.origins {
            let Some(suffix) = place_suffix_after_prefix(origin, &value_origin.origin) else {
                continue;
            };
            let place = place_with_suffix(&value_origin.place, &suffix, origin.ty);
            if !out.iter().any(|existing| existing == &place) {
                out.push(place);
            }
        }
        out
    }

    /// raw view origin を別の summary 用 table へ materialize するための snapshot を返す。
    ///
    /// 通常の問い合わせは `origin_for` / `origins_for` を使う。ここでは release
    /// may-summary が path ごとの origin を alias group へ変換するため、内部表現を
    /// 変更可能な参照として漏らさず、値の組として返す。
    pub(super) fn origin_pairs(&self) -> Vec<(Place, Place)> {
        self.origins
            .iter()
            .map(|origin| (origin.place.clone(), origin.origin.clone()))
            .collect()
    }

    pub(super) fn clear_prefix(&mut self, place: &Place) {
        self.origins.retain(|origin| {
            place_suffix_after_prefix(&origin.place, place).is_none()
                && place_suffix_after_prefix(&origin.origin, place).is_none()
        });
    }

    pub(super) fn merge_paths<'a>(
        paths: impl IntoIterator<Item = &'a RawValueOrigins>,
    ) -> RawValueOrigins {
        let paths = paths.into_iter().collect::<Vec<_>>();
        let mut out = RawValueOrigins::default();
        if let Some(first) = paths.first() {
            for origin in &first.origins {
                if paths
                    .iter()
                    .skip(1)
                    .all(|path| path.origins.iter().any(|existing| existing == origin))
                {
                    out.set(&origin.place, &origin.origin);
                }
            }
        }
        out
    }

    fn step(&self, place: &Place) -> Option<Place> {
        self.origins
            .iter()
            .filter_map(|origin| {
                place_suffix_after_prefix(place, &origin.place)
                    .map(|suffix| place_with_suffix(&origin.origin, &suffix, place.ty))
            })
            .min_by_key(|candidate| candidate.projections.len())
    }

    fn set(&mut self, place: &Place, origin: &Place) {
        self.origins.retain(|existing| existing.place != *place);
        if place == origin
            || !value_origin_place_is_stable(place) && !value_origin_place_is_stable(origin)
        {
            return;
        }
        self.origins.push(ValueOrigin {
            place: place.clone(),
            origin: origin.clone(),
        });
    }
}

fn value_origin_place_is_stable(place: &Place) -> bool {
    matches!(
        place.root,
        PlaceRoot::Local(_) | PlaceRoot::I32Constant(_) | PlaceRoot::Return | PlaceRoot::Storage(_)
    )
}

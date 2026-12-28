extern crate alloc;

use alloc::vec::Vec;

use super::model::{Place, PlaceRoot};
use super::place_utils::place_with_suffix;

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
                let suffix = entry.place.suffix_after(source)?;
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
                let place = place_with_suffix(target, suffix, entry.place.ty);
                Some((place, entry.origin.clone()))
            })
            .collect::<Vec<_>>();
        for (place, origin) in fields {
            self.record_stable_origin(&place, &origin);
        }
    }

    pub(super) fn origin_for(&self, place: &Place) -> Place {
        let mut current = None;
        for _ in 0..=self.origins.len() {
            let previous = current.as_ref().unwrap_or(place);
            let Some(next) = self.step(previous) else {
                break;
            };
            if next == *previous {
                break;
            }
            current = Some(next);
        }
        current.unwrap_or_else(|| place.clone())
    }

    pub(super) fn origins_for(&self, place: &Place) -> Vec<Place> {
        let mut out = Vec::new();
        for _ in 0..=self.origins.len() {
            let current = out.last().unwrap_or(place);
            let Some(next) = self.step(current) else {
                break;
            };
            if next == *current || out.contains(&next) {
                break;
            }
            out.push(next);
        }
        out
    }

    pub(super) fn places_with_origin(&self, origin: &Place) -> Vec<Place> {
        let mut out = Vec::new();
        for value_origin in &self.origins {
            let Some(suffix) = origin.suffix_after(&value_origin.origin) else {
                continue;
            };
            let place = place_with_suffix(&value_origin.place, suffix, origin.ty);
            if !out.iter().any(|existing| existing == &place) {
                out.push(place);
            }
        }
        out
    }

    /// 登録順で由来を列挙する。呼び出し側で保持する組だけを複製する。
    pub(super) fn origin_pairs(&self) -> impl Iterator<Item = (&Place, &Place)> {
        self.origins.iter().map(|entry| (&entry.place, &entry.origin))
    }

    /// 局所変数を経由して結果に転記した値は、スコープ外の供給元と対応付ける。
    /// 参照先の内容は後から変化し得るため、値の射影だけをたどる。
    pub(super) fn preserve_scalar_result(&mut self, result: &Place, locals: &[Place]) {
        use super::initialized_alias_i32_offset::place_has_raw_address_projection;
        let retiring = |place: &Place| {
            locals.iter().any(|local| place.suffix_after(local).is_some())
        };
        for index in 0..self.origins.len() {
            let entry = &self.origins[index];
            if entry.place.suffix_after(result).is_none()
                || place_has_raw_address_projection(&entry.place)
                || place_has_raw_address_projection(&entry.origin)
                || !retiring(&entry.origin)
            {
                continue;
            }
            let source = self.origins_for(&entry.origin).into_iter()
                .take_while(|place| place != &entry.place && !place_has_raw_address_projection(place))
                .find(|place| !retiring(place));
            if let Some(source) = source.filter(value_origin_place_is_stable) {
                self.origins[index].origin = source;
            }
        }
    }

    pub(super) fn clear_prefix(&mut self, place: &Place) {
        self.origins.retain(|origin| {
            origin.place.suffix_after(place).is_none()
                && origin.origin.suffix_after(place).is_none()
        });
    }

    pub(super) fn merge_paths<'a>(
        paths: impl Iterator<Item = &'a Self> + Clone,
    ) -> Self {
        Self {
            origins: super::initialized_alias::common_facts(paths.map(|p| p.origins.as_slice())),
        }
    }

    fn step(&self, place: &Place) -> Option<Place> {
        self.origins
            .iter()
            .filter_map(|origin| {
                let suffix = place.suffix_after(&origin.place)?;
                Some((&origin.origin, suffix))
            })
            .min_by_key(|(base, suffix)| base.projections.len() + suffix.len())
            .map(|(base, suffix)| place_with_suffix(base, suffix, place.ty))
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

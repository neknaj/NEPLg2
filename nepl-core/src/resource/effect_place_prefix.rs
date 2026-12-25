use alloc::vec::Vec;

use super::model::Place;
pub(super) use super::place_utils::place_suffix_after_prefix;

pub(super) fn replace_place_prefix(
    place: &Place,
    prefix: &Place,
    replacement: &Place,
) -> Option<Place> {
    let suffix = place.suffix_after(prefix)?;
    let mut out = replacement.clone();
    out.projections.extend_from_slice(suffix);
    if !suffix.is_empty() {
        out.ty = place.ty;
    }
    Some(out)
}

pub(super) fn place_has_prefix(place: &Place, prefix: &Place) -> bool {
    place.suffix_after(prefix).is_some()
}

pub(super) fn groups_overlap(left: &[Place], right: &[Place]) -> bool {
    left.iter().any(|place| right.contains(place))
}

pub(super) fn push_unique_place(target: &mut Vec<Place>, place: Place) {
    if !target.contains(&place) {
        target.push(place);
    }
}

pub(super) fn push_unique_places(target: &mut Vec<Place>, source: &[Place]) {
    for place in source {
        if !target.contains(place) {
            target.push(place.clone());
        }
    }
}

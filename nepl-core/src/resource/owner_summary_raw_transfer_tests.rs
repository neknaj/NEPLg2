use alloc::string::String;
use alloc::vec;

use super::*;

fn place(name: &str) -> Place {
    Place::local(String::from(name), crate::types::TypeId(0))
}

#[test]
fn non_owning_raw_address_view_does_not_transfer_owner_alias() {
    let source = place("source");
    let target = place("target");
    let mut aliases = vec![source.clone()];
    let mut raw_views = RawAddressViewTable::default();

    let transferred = push_transferred_raw_owner_view_aliases(
        &mut aliases,
        &mut raw_views,
        &source,
        &target,
        RawAddressViewKind::NonOwningProjection,
    );

    assert!(!transferred);
    assert!(!aliases.contains(&target));
    assert!(raw_views.contains_non_owning_projection(&target));
}

#[test]
fn offset_raw_address_view_transfers_owner_alias() {
    let source = place("source");
    let target = place("target");
    let mut aliases = vec![source.clone()];
    let mut raw_views = RawAddressViewTable::default();

    let transferred = push_transferred_raw_owner_view_aliases(
        &mut aliases,
        &mut raw_views,
        &source,
        &target,
        RawAddressViewKind::Offset,
    );

    assert!(transferred);
    assert!(aliases.contains(&target));
}

#[test]
fn offset_from_non_owning_projection_stays_non_owning() {
    let source = place("source");
    let target = place("target");
    let mut aliases = vec![source.clone()];
    let mut raw_views = RawAddressViewTable::default();
    raw_views.mark_non_owning_projection(&source);

    let transferred = push_transferred_raw_owner_view_aliases(
        &mut aliases,
        &mut raw_views,
        &source,
        &target,
        RawAddressViewKind::Offset,
    );

    assert!(!transferred);
    assert!(!aliases.contains(&target));
    assert!(raw_views.contains_non_owning_projection(&target));
}

#[test]
fn offset_from_non_owning_stays_non_owning() {
    let source = place("source");
    let target = place("target");
    let mut aliases = vec![source.clone()];
    let mut raw_views = RawAddressViewTable::default();
    raw_views.mark_non_owning(&source);

    let transferred = push_transferred_raw_owner_view_aliases(
        &mut aliases,
        &mut raw_views,
        &source,
        &target,
        RawAddressViewKind::Offset,
    );

    assert!(!transferred);
    assert!(!aliases.contains(&target));
    assert!(raw_views.contains_non_owning(&target));
}

#[test]
fn offsets_of_non_owning_fields_preserve_the_projection_in_summaries() {
    use crate::resource::model::{PlaceProjection, ResourceOffset};

    for kind in [RawAddressViewKind::MemPtrOffset, RawAddressViewKind::Offset] {
        let ptr = place("p");
        let raw = ptr.clone().with_projection(
            PlaceProjection::Field { index: 0, offset_bytes: 0 }, ptr.ty,
        );
        let first = raw.clone().with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Known(8)), ptr.ty,
        );
        let second = first.clone().with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Known(4)), ptr.ty,
        );
        let target = place("q");
        let mut views = RawAddressViewTable::default();
        views.mark_non_owning_projection(&raw);
        let mut aliases = vec![raw.clone()];
        assert!(!push_transferred_raw_owner_view_aliases(
            &mut aliases, &mut views, &second, &target, kind,
        ));
        assert!(views.contains_non_owning_projection(&target));
        assert_eq!(aliases, [raw.clone()]);

        views.mark_non_owning(&first);
        assert!(!push_transferred_raw_owner_view_aliases(
            &mut aliases, &mut views, &second, &target, kind,
        ));
        assert!(views.contains_non_owning(&target));
        assert!(!views.contains_non_owning_projection(&target));

        // この位置自身に別の所有区分があれば、最も近い記録を使う。
        views.mark(&second);
        assert!(push_transferred_raw_owner_view_aliases(
            &mut aliases, &mut views, &second, &target, kind,
        ));
        assert!(aliases.contains(&target));
    }
}

#[test]
fn an_offset_cannot_inherit_a_view_through_a_cell_or_an_unrelated_field() {
    use crate::resource::model::{PlaceProjection, ResourceOffset};

    let ptr = place("p");
    let target = place("q");
    for projection in [
        PlaceProjection::Deref,
        PlaceProjection::Field { index: 1, offset_bytes: 4 },
    ] {
        let nested = ptr.clone().with_projection(projection, ptr.ty);
        let source = nested.clone().with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::Known(8)), ptr.ty,
        );
        let mut views = RawAddressViewTable::default();
        views.mark_non_owning_projection(&ptr);
        let mut aliases = vec![nested];
        assert!(push_transferred_raw_owner_view_aliases(
            &mut aliases, &mut views, &source, &target, RawAddressViewKind::MemPtrOffset,
        ));
        assert!(!views.contains_non_owning(&target));
        assert!(aliases.contains(&target));
    }
}

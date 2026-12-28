extern crate alloc;

use alloc::string::String;

use crate::types::TypeId;

use super::initialized_alias_origin::RawValueOrigins;
use super::model::{Place, PlaceProjection, ResourceId};

#[test]
fn copy_stable_origin_follows_temporary_source_origin() {
    let ty = TypeId(1);
    let source = Place::local(String::from("data_len"), ty);
    let temporary = Place::temporary(ResourceId(1), ty);
    let raw_cell = Place::temporary(ResourceId(2), ty).with_projection(PlaceProjection::Deref, ty);
    let mut origins = RawValueOrigins::default();

    origins.copy_stable_origin(&source, &temporary);
    origins.copy_stable_origin(&temporary, &raw_cell);

    assert_eq!(origins.origin_for(&raw_cell), source);
}

#[test]
fn aggregate_retains_scalar_fields_without_copying_pointee_origins() {
    let ty = TypeId(1);
    let index = Place::local(String::from("count"), ty);
    let buffer = Place::temporary(ResourceId(1), ty);
    let wrapper = Place::temporary(ResourceId(2), ty);
    let field = PlaceProjection::Field {
        index: 0,
        offset_bytes: 0,
    };
    let count = buffer.clone().with_projection(field.clone(), ty);
    let pointer = buffer.clone().with_projection(PlaceProjection::Deref, ty);
    let nested_count = wrapper.clone().with_projection(field, ty);
    let nested_pointer = wrapper.clone().with_projection(PlaceProjection::Deref, ty);
    let mut origins = RawValueOrigins::default();
    origins.copy_stable_origin(&index, &count);
    origins.copy_stable_origin(&index, &pointer);
    origins.copy_field_origins(&buffer, &wrapper);
    origins.clear_prefix(&buffer);

    assert_eq!(origins.origin_for(&nested_count), index);
    assert_eq!(origins.origin_for(&nested_pointer), nested_pointer);
    origins.clear_prefix(&index);
    assert_eq!(origins.origin_for(&nested_count), nested_count);
}

#[test]
fn scope_keeps_the_value_source_but_does_not_follow_a_raw_cell() {
    let ty = TypeId(1);
    let input = Place::local(String::from("input"), ty);
    let first = Place::local(String::from("first"), ty);
    let second = Place::local(String::from("second"), ty);
    let cell = Place::local(String::from("ptr"), ty).with_projection(PlaceProjection::Deref, ty);
    let output = Place::temporary(ResourceId(1), ty);
    let field = output.clone().with_projection(PlaceProjection::Field {
        index: 1,
        offset_bytes: 4,
    }, ty);
    let unrelated = Place::temporary(ResourceId(2), ty);
    let locals = [first.clone(), second.clone()];
    for original in [&input, &cell] {
        let mut origins = RawValueOrigins::default();
        origins.copy_stable_origin(&input, &cell);
        origins.copy_stable_origin(original, &first);
        origins.copy_stable_origin(&first, &second);
        origins.copy_stable_origin(&second, &field);
        origins.copy_stable_origin(&second, &unrelated);
        origins.preserve_scalar_result(&output, &locals);
        for local in &locals {
            origins.clear_prefix(local);
        }
        let expected = if original == &cell { &field } else { &input };
        assert_eq!(&origins.origin_for(&field), expected);
        assert_eq!(origins.origin_for(&unrelated), unrelated);
    }
}

#[test]
fn origins_for_keeps_intermediate_stable_local_source_before_raw_cell_origin() {
    let ty = TypeId(1);
    let raw_cell =
        Place::local(String::from("used_ptr"), ty).with_projection(PlaceProjection::Deref, ty);
    let used = Place::local(String::from("used"), ty);
    let used_read = Place::temporary(ResourceId(1), ty);
    let mut origins = RawValueOrigins::default();

    origins.copy_stable_origin(&raw_cell, &used);
    origins.copy_stable_origin(&used, &used_read);

    assert_eq!(origins.origin_for(&used_read), raw_cell);
    assert_eq!(origins.origins_for(&used_read), alloc::vec![used, raw_cell]);
}

use alloc::string::String;

use crate::types::TypeCtx;

use super::cell_state::CellTable;
use super::cell_state_raw_range::InitializedRawRangeUnit::{Bytes, Elements};
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, ResourceId};

fn merge(
    left: &CellTable,
    right: &CellTable,
    left_aliases: &RawCellAddressAliases,
    right_aliases: &RawCellAddressAliases,
) -> CellTable {
    let aliases = [left_aliases, right_aliases];
    CellTable::merge_path_refs_with_raw_aliases(
        &[left, right],
        &aliases,
        &RawCellAddressAliases::merge_path_refs(&aliases),
    )
}

#[test]
fn a_one_sided_alias_cannot_prove_initialization_on_the_other_path() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let source = Place::local(String::from("source"), ty);
    let result = Place::temporary(ResourceId(1), ty);
    let count = Place::i32_constant(4, ty);
    let left_aliases = RawCellAddressAliases::default();
    let mut right_aliases = RawCellAddressAliases::default();
    right_aliases.mark(&source);
    right_aliases.copy_alias_if_tracked(&source, &result);
    assert_eq!(right_aliases.canonicalize(&result), source);
    let mut left = CellTable::default();
    left.mark_initialized_raw_byte_range(&result, &count, Bytes, ty);
    let mut right = CellTable::default();
    right.mark_initialized_raw_byte_range(&source, &count, Bytes, ty);

    for merged in [
        merge(&left, &right, &left_aliases, &right_aliases),
        merge(&right, &left, &right_aliases, &left_aliases),
    ] {
        assert!(!merged.raw_cell_initialized_by_byte_range(&source, ty, &left_aliases, &types));
        assert!(merged.raw_cell_initialized_by_byte_range(&result, ty, &left_aliases, &types));
    }
}

#[test]
fn ranges_with_different_lengths_keep_the_common_prefix_in_either_order() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let address = Place::local(String::from("address"), ty);
    let aliases = RawCellAddressAliases::default();
    let mut short = CellTable::default();
    let mut long = CellTable::default();
    short.mark_initialized_raw_byte_range(&address, &Place::i32_constant(4, ty), Bytes, ty);
    long.mark_initialized_raw_byte_range(&address, &Place::i32_constant(8, ty), Bytes, ty);
    for merged in [
        merge(&long, &short, &aliases, &aliases),
        merge(&short, &long, &aliases, &aliases),
    ] {
        assert_eq!(
            merged.initialized_raw_byte_ranges(),
            short.initialized_raw_byte_ranges()
        );
    }
}

#[test]
fn matching_address_and_count_do_not_override_element_type_or_stride() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let address = Place::local(String::from("address"), ty);
    let count = Place::i32_constant(4, ty);
    let aliases = RawCellAddressAliases::default();
    let mut left = CellTable::default();
    left.mark_initialized_raw_byte_range(&address, &count, Elements { stride: 4 }, ty);
    let mut right = CellTable::default();
    right.add_initialized_raw_byte_range(&address, &count, Elements { stride: 8 }, ty);
    right.add_initialized_raw_byte_range(&address, &count, Elements { stride: 4 }, types.f32());
    right.add_initialized_raw_byte_range(&address, &count, Bytes, ty);
    assert!(merge(&left, &right, &aliases, &aliases)
        .initialized_raw_byte_ranges()
        .is_empty());
}

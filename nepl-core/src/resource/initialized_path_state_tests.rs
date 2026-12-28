use alloc::format;
use alloc::string::String;
use alloc::vec;

use crate::ast::Effect;
use crate::function_identity::FunctionValueIdentity;
use crate::resource::model::{CellState, Place, ResourceFunctionValueKind};
use crate::types::TypeCtx;
use crate::types::TypeId;

use super::*;

fn empty_resource_check_state() -> ResourceCheckState {
    ResourceCheckState::new(
        CellTable::default(),
        CollectionSlotStateTable::new(),
        RawCellAddressAliases::default(),
        FunctionAliasTable::default(),
        PendingRawReallocs::default(),
        PendingVariantRawCellInitializations::default(),
    )
}

#[test]
fn equal_control_states_keep_only_the_read_causes_common_to_both_paths() {
    use super::super::place_utils::raw_memory_cell_place;

    let ty = TypeId(1);
    let address = Place::local(String::from("buffer"), ty);
    let cell = raw_memory_cell_place(&address, ty);
    let mut initialized = CellTable::default();
    initialized.mark_initialized(&cell);
    let mut partial = empty_resource_check_state();
    partial.cells = CellTable::merge_paths(&[initialized, CellTable::default()]);
    let mut invalidated = partial.clone();
    invalidated.cells.invalidate_possible_raw_cells_under(&address);
    for mut states in [
        vec![partial.clone(), invalidated.clone()],
        vec![invalidated, partial],
    ] {
        assert!(!path_states_need_replay(&states));
        dedup_resource_check_states(&mut states);
        assert_eq!(states.len(), 1);
        let cells = &states[0].cells;
        let state = cells.availability_state(&cell);
        assert_eq!(cells.read_failure_state(&cell, state), CellState::MaybeMoved);
    }
}

fn resource_check_state_with_function_alias(index: usize) -> ResourceCheckState {
    let mut function_aliases = FunctionAliasTable::default();
    let name = format!("f{index}");
    function_aliases.set_alias(
        &Place::local(String::from("callback"), TypeId(0)),
        FunctionValueIdentity::new(String::from(name), None, TypeId(0), Effect::Pure, vec![]),
        ResourceFunctionValueKind::Plain,
    );
    ResourceCheckState::new(
        CellTable::default(),
        CollectionSlotStateTable::new(),
        RawCellAddressAliases::default(),
        function_aliases,
        PendingRawReallocs::default(),
        PendingVariantRawCellInitializations::default(),
    )
}

fn resource_check_state_with_result_variant(index: usize, result: &Place) -> ResourceCheckState {
    let mut state = empty_resource_check_state();
    let variant = if index % 2 == 0 {
        "Result::Ok"
    } else {
        "Result::Err"
    };
    state
        .variant_initializations
        .record_concrete_variant(result, variant);
    state
}

#[test]
fn field_alias_survives_parent_alias_in_either_registration_order() {
    use super::super::model::{PlaceProjection, ResourceId};

    let mut types = TypeCtx::new();
    let ty = types.i32();
    let pair = types.tuple(vec![ty, ty]);
    let ptr = Place::local(String::from("p"), pair);
    let copy = Place::temporary(ResourceId(1), pair);
    let raw = Place::local(String::from("raw"), ty);
    let field = |index, offset_bytes| {
        ptr.clone().with_projection(PlaceProjection::Field { index, offset_bytes }, ty)
    };
    let mut paths = [empty_resource_check_state(), empty_resource_check_state()];
    let first = field(0, 0);
    let sibling = field(1, 4);
    for (i, path) in paths.iter_mut().enumerate() {
        let mut pairs = [(&ptr, &copy), (&first, &raw)];
        if i == 1 {
            pairs.reverse();
        }
        for (from, to) in pairs {
            path.raw_aliases.copy_explicit_raw_address_alias(from, to);
        }
        let aliases = &path.raw_aliases;
        assert_eq!(aliases.canonicalize(&first), aliases.canonicalize(&raw));
        assert_ne!(aliases.canonicalize(&sibling), aliases.canonicalize(&raw));
    }
    for _ in 0..2 {
        let merged = merge_resource_check_states(&paths);
        let aliases = &merged.raw_aliases;
        assert!(aliases.aliases_for(&first).contains(&raw));
        assert!(!aliases.aliases_for(&sibling).contains(&raw));
        paths.reverse();
    }
}

#[test]
fn path_merge_proves_only_common_addresses_but_keeps_possible_release_sources() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let left = Place::local(String::from("left"), ty);
    let right = Place::local(String::from("right"), ty);
    let output = Place::temporary(super::super::model::ResourceId(3), ty);
    let copy = Place::temporary(super::super::model::ResourceId(4), ty);
    let mut states = vec![empty_resource_check_state(), empty_resource_check_state()];
    for (state, source) in states.iter_mut().zip([&left, &right]) {
        state
            .raw_aliases
            .copy_explicit_raw_address_alias(source, &output);
        state
            .raw_aliases
            .copy_explicit_raw_address_alias(&output, &copy);
        state.cells.mark_initialized_raw_byte_range(
            &left,
            &Place::i32_constant(4, ty),
            super::super::cell_state_raw_range::InitializedRawRangeUnit::Bytes,
            ty,
        );
    }
    for _ in 0..2 {
        let merged = merge_resource_check_states(&states);
        let mut aliases = merged.raw_aliases;
        let address = aliases.canonicalize(&output);
        assert!(!merged
            .cells
            .raw_cell_initialized_by_byte_range(&address, ty, &aliases, &types));
        assert!(merged
            .cells
            .raw_cell_initialized_by_byte_range(&left, ty, &aliases, &types));
        assert_eq!(address, aliases.canonicalize(&copy));
        assert!(!aliases.aliases_for(&left).contains(&right));
        assert!(!aliases.aliases_for(&copy).contains(&left));
        let saved = Place::local(String::from("saved"), ty);
        aliases.copy_alias_if_tracked(&copy, &saved);
        aliases.clear(&output);
        let sources = aliases.possible_aliases_for(&saved);
        assert!(sources.contains(&left));
        assert!(sources.contains(&right));
        assert!(!sources.contains(&output));
        assert!(!aliases.aliases_for(&saved).contains(&right));
        aliases.clear(&saved);
        assert_eq!(aliases.possible_aliases_for(&saved), vec![saved]);
        states.reverse();
    }
}

#[test]
fn release_invalidates_only_the_ranges_reachable_through_a_possible_alias() {
    use super::super::cell_state_raw_range::InitializedRawRangeUnit::Bytes;
    use super::super::place_utils::raw_memory_cell_place;
    use super::super::raw_cell_lifecycle::RawCellLifecycleEvent;
    let types = TypeCtx::new();
    let ty = types.i32();
    let left = Place::local(String::from("left"), ty);
    let right = Place::local(String::from("right"), ty);
    let unrelated = Place::local(String::from("unrelated"), ty);
    let choice = Place::local(String::from("choice"), ty);
    let mut states = vec![empty_resource_check_state(), empty_resource_check_state()];
    for (state, source) in states.iter_mut().zip([&left, &right]) {
        state.raw_aliases.copy_explicit_raw_address_alias(source, &choice);
        for address in [&left, &right, &unrelated] {
            state.cells.mark_owned_raw_storage_root(address);
            state.cells.mark_initialized(&raw_memory_cell_place(address, ty));
            state.cells.mark_initialized_raw_byte_range(address, &Place::i32_constant(4, ty), Bytes, ty);
        }
    }

    for event in [
        RawCellLifecycleEvent::ReleaseStorage { address: &choice },
        RawCellLifecycleEvent::DiscardCellsUnderAddress { address: &choice },
        RawCellLifecycleEvent::ReallocSuccessTransfer {
            source: &choice,
            result: &Place::local(String::from("replacement"), ty),
            count: Some(&Place::i32_constant(4, ty)),
            collection_managed_non_copy_cells: &[],
        },
    ] {
        let mut state = merge_resource_check_states(&states);
        state.cells.apply_raw_cell_lifecycle_event(event, &mut state.raw_aliases, &types);
        for address in [&left, &right] {
            assert!(!state.cells.raw_cell_initialized_by_byte_range(address, ty, &state.raw_aliases, &types));
            assert_eq!(state.cells.availability_state(&raw_memory_cell_place(address, ty)), CellState::MaybeMoved);
            assert!(state.cells.owns_raw_storage_under(address));
        }
        assert!(state.cells.raw_cell_initialized_by_byte_range(&unrelated, ty, &state.raw_aliases, &types));
        assert_eq!(state.cells.availability_state(&raw_memory_cell_place(&unrelated, ty)), CellState::Initialized(ty));
    }
}

#[test]
fn path_alternatives_merge_to_single_state_after_precision_budget() {
    let alternatives = (0..=MAX_PATH_SENSITIVE_ALTERNATIVES)
        .map(resource_check_state_with_function_alias)
        .collect::<Vec<_>>();

    let ResourcePathAlternatives::Feasible(states) =
        ResourcePathAlternatives::from_states(alternatives)
    else {
        panic!("from_states should keep feasible path alternatives");
    };

    assert_eq!(states.len(), 1);
}

#[test]
fn match_replays_only_when_paths_disagree_on_reachable_arms() {
    use crate::resource::initialized::op_can_run_on_merged_path_state;
    use crate::resource::model::{ResourceMatchArm, ResourceMatchPattern};
    use crate::span::Span;

    let result = Place::local(String::from("result"), TypeId(0));
    let output = Place::local(String::from("output"), TypeId(1));
    let op = ResourceOp::Match {
        output: output.clone(),
        scrutinee: result.clone(),
        scrutinee_is_borrow_target: false,
        arms: vec![ResourceMatchArm {
            pattern: ResourceMatchPattern::Variant(String::from("Result::Ok")),
            bind_local: None,
            bind_source_name: None,
            bind_mode: None,
            ops: vec![],
            value: output,
            span: Span::dummy(),
        }],
        span: Span::dummy(),
    };
    let ok = resource_check_state_with_result_variant(0, &result);
    let err = resource_check_state_with_result_variant(1, &result);
    let unknown = empty_resource_check_state();
    assert!(op_can_run_on_merged_path_state(
        &op,
        &[ok.clone(), ok.clone()]
    ));
    assert!(!op_can_run_on_merged_path_state(&op, &[ok, err.clone()]));
    assert!(!op_can_run_on_merged_path_state(&op, &[err, unknown]));
}

#[test]
fn path_alternatives_preserve_call_result_variants_when_budgeting() {
    let result = Place::local(String::from("result"), TypeId(0));
    let alternatives = (0..=MAX_PATH_SENSITIVE_ALTERNATIVES)
        .map(|index| resource_check_state_with_result_variant(index, &result))
        .collect::<Vec<_>>();

    let ResourcePathAlternatives::Feasible(states) =
        ResourcePathAlternatives::from_states_preserving_result_variants(alternatives, &result)
    else {
        panic!("from_states should keep feasible path alternatives");
    };

    assert_eq!(states.len(), 2);
    assert!(states
        .iter()
        .any(|state| { state.variant_initializations.concrete_variant(&result) == Some("Ok") }));
    assert!(states
        .iter()
        .any(|state| { state.variant_initializations.concrete_variant(&result) == Some("Err") }));
}

#[test]
fn path_alternatives_drop_duplicate_states_before_precision_budgeting() {
    let state = empty_resource_check_state();
    let alternatives = vec![state; MAX_PATH_SENSITIVE_ALTERNATIVES + 1];

    let ResourcePathAlternatives::Feasible(states) =
        ResourcePathAlternatives::from_states(alternatives)
    else {
        panic!("from_states should keep feasible path alternatives");
    };

    assert_eq!(states.len(), 1);
}

#[test]
fn path_replay_keeps_branch_local_cell_facts() {
    let value = Place::local(String::from("value"), TypeId(1));
    let mut initialized_path = empty_resource_check_state();
    initialized_path
        .cells
        .set_state(&value, CellState::Initialized(value.ty));
    let uninitialized_path = empty_resource_check_state();

    assert!(path_states_need_replay(&[
        initialized_path,
        uninitialized_path
    ]));
}

#[test]
fn path_replay_keeps_branch_local_raw_alias_facts() {
    let value = Place::local(String::from("value"), TypeId(1));
    let mut constant_path = empty_resource_check_state();
    constant_path.raw_aliases.set_i32_value(&value, 1);
    let unknown_path = empty_resource_check_state();

    assert!(path_states_need_replay(&[constant_path, unknown_path]));
}

#[test]
fn unit_control_output_drops_scalar_only_path_replay() {
    let types = TypeCtx::new();
    let value = Place::local(String::from("value"), TypeId(1));
    let output = Place::local(String::from("output"), types.unit());
    let mut left = empty_resource_check_state();
    left.cells.mark_initialized(&value);
    left.raw_aliases.set_i32_value(&value, 1);
    let mut right = empty_resource_check_state();
    right.cells.mark_initialized(&value);

    assert!(!control_path_states_need_replay(
        &types,
        &[left, right],
        &output
    ));
}

#[test]
fn copy_control_output_drops_concrete_variant_only_path_replay() {
    let types = TypeCtx::new();
    let value = Place::local(String::from("value"), TypeId(1));
    let output = Place::local(String::from("output"), types.unit());
    let left = resource_check_state_with_result_variant(0, &value);
    let right = resource_check_state_with_result_variant(1, &value);

    assert!(!control_path_states_need_replay(
        &types,
        &[left, right],
        &output
    ));
}

#[test]
fn non_copy_control_output_keeps_concrete_variant_path_replay() {
    let types = TypeCtx::new();
    let value = Place::local(String::from("value"), TypeId(1));
    let output = Place::local(String::from("output"), types.str());
    let left = resource_check_state_with_result_variant(0, &value);
    let right = resource_check_state_with_result_variant(1, &value);

    assert!(control_path_states_need_replay(
        &types,
        &[left, right],
        &output
    ));
}

#[test]
fn unit_control_output_keeps_paths_that_merge_to_maybe_moved() {
    let types = TypeCtx::new();
    let value = Place::local(String::from("value"), types.str());
    let output = Place::local(String::from("output"), types.unit());
    let mut initialized = empty_resource_check_state();
    initialized.cells.mark_initialized(&value);
    let uninitialized = empty_resource_check_state();

    assert!(control_path_states_need_replay(
        &types,
        &[initialized, uninitialized],
        &output
    ));
}

#[test]
fn unit_control_output_keeps_non_scalar_resource_path_differences() {
    let types = TypeCtx::new();
    let output = Place::local(String::from("output"), types.unit());
    let mut left = empty_resource_check_state();
    left.function_aliases.set_alias(
        &Place::local(String::from("callback"), TypeId(0)),
        FunctionValueIdentity::new(String::from("left"), None, TypeId(0), Effect::Pure, vec![]),
        ResourceFunctionValueKind::Plain,
    );
    let right = empty_resource_check_state();

    assert!(control_path_states_need_replay(
        &types,
        &[left, right],
        &output
    ));
}

#[test]
fn loop_paths_drop_scalar_only_path_replay() {
    let types = TypeCtx::new();
    let value = Place::local(String::from("value"), types.i32());
    let mut left = empty_resource_check_state();
    left.cells.mark_initialized(&value);
    left.raw_aliases.set_i32_value(&value, 1);
    let mut right = empty_resource_check_state();
    right.cells.mark_initialized(&value);

    assert!(!loop_path_states_need_replay_with_merged(
        &types,
        &[left, right],
        None
    ));
}

#[test]
fn loop_paths_keep_raw_address_alias_only_path_replay() {
    let types = TypeCtx::new();
    let source = Place::local(String::from("source"), TypeId(0));
    let target = Place::local(String::from("target"), TypeId(0));
    let mut left = empty_resource_check_state();
    left.raw_aliases
        .copy_explicit_raw_address_alias(&source, &target);
    let right = empty_resource_check_state();

    assert!(loop_path_states_need_replay_with_merged(
        &types,
        &[left, right],
        None
    ));
}

#[test]
fn loop_paths_drop_raw_view_origin_only_path_replay() {
    let types = TypeCtx::new();
    let source = Place::local(String::from("source"), TypeId(0));
    let target = Place::local(String::from("target"), TypeId(0));
    let mut left = empty_resource_check_state();
    left.raw_aliases
        .record_raw_address_view_origin(&source, &target);
    let right = empty_resource_check_state();

    assert!(!loop_path_states_need_replay_with_merged(
        &types,
        &[left, right],
        None
    ));
}

#[test]
fn loop_paths_keep_non_copy_maybe_moved_merge() {
    let types = TypeCtx::new();
    let value = Place::local(String::from("value"), types.str());
    let mut initialized = empty_resource_check_state();
    initialized.cells.mark_initialized(&value);
    let uninitialized = empty_resource_check_state();

    assert!(loop_path_states_need_replay_with_merged(
        &types,
        &[initialized, uninitialized],
        None
    ));
}

#[test]
fn loop_paths_keep_resource_payload_differences() {
    let types = TypeCtx::new();
    let left = resource_check_state_with_function_alias(0);
    let right = empty_resource_check_state();

    assert!(loop_path_states_need_replay_with_merged(
        &types,
        &[left, right],
        None
    ));
}

#[test]
fn precision_budget_preserves_length_for_each_initialized_prefix() {
    use crate::resource::collection_slot_lifecycle::CollectionSlotState;
    use crate::resource::model::{PlaceProjection, ResourceOffset};

    let ty = TypeCtx::new().i32();
    let buffer = Place::local(String::from("buffer"), ty);
    let length = buffer.clone().with_projection(
        PlaceProjection::Field {
            index: 0,
            offset_bytes: 0,
        },
        ty,
    );
    let slot = |index: usize| {
        buffer
            .clone()
            .with_projection(
                PlaceProjection::StorageOffset(ResourceOffset::Known(index * 4)),
                ty,
            )
            .with_projection(PlaceProjection::Deref, ty)
    };
    let count = MAX_PATH_SENSITIVE_ALTERNATIVES;
    let mut alternatives = Vec::new();
    for live in 0..=count {
        let mut path = empty_resource_check_state();
        path.raw_aliases.set_i32_value(&length, live as i32);
        for index in 0..count {
            let state = if index < live {
                CollectionSlotState::Initialized(ty)
            } else {
                CollectionSlotState::Dropped(ty)
            };
            path.collection_slots.set_slot_state(&slot(index), state);
        }
        alternatives.push(path);
    }
    let mut derived = alternatives[1].clone();
    let before = Place::local(String::from("before"), ty);
    derived.raw_aliases.clear_scalar_facts(&length);
    derived.raw_aliases.set_i32_value(&before, 2);
    derived.raw_aliases.add_i32_offset(&before, &length, -1);
    assert_eq!(derived.raw_aliases.i32_value(&length), Some(1));
    alternatives.push(derived);
    let mut hole = alternatives[0].clone();
    hole.collection_slots
        .set_slot_state(&slot(1), CollectionSlotState::Initialized(ty));
    assert!(initialized_prefix_groups(&[alternatives[0].clone(), hole]).is_none());

    let joined = ResourcePathAlternatives::from_states(alternatives)
        .into_feasible_states()
        .unwrap();
    assert_eq!(joined.len(), count + 1);
    for (len, state) in joined.into_iter().enumerate() {
        assert_eq!(state.raw_aliases.i32_value(&length), Some(len as i32));
        for index in 0..count {
            let expected = if index < len {
                CollectionSlotState::Initialized(ty)
            } else {
                CollectionSlotState::Dropped(ty)
            };
            assert_eq!(state.collection_slots.state(&slot(index)), expected);
        }
    }
}

#[test]
fn slots_of_independent_owners_require_a_conservative_join() {
    use crate::resource::collection_slot_lifecycle::CollectionSlotState;
    use crate::resource::model::{PlaceProjection, ResourceOffset};

    let ty = TypeCtx::new().i32();
    let mut alternatives = Vec::new();
    for index in 0..=MAX_PATH_SENSITIVE_ALTERNATIVES {
        let mut state = empty_resource_check_state();
        let item = Place::local(format!("buffer{index}"), ty)
            .with_projection(PlaceProjection::StorageOffset(ResourceOffset::Known(0)), ty)
            .with_projection(PlaceProjection::Deref, ty);
        state
            .collection_slots
            .set_slot_state(&item, CollectionSlotState::Initialized(ty));
        alternatives.push(state);
    }
    let joined = ResourcePathAlternatives::from_states(alternatives)
        .into_feasible_states()
        .unwrap();
    let [state] = joined.as_slice() else {
        panic!("too many slots to preserve a separate state per path");
    };
    assert_eq!(
        state.collection_slots.entries().len(),
        MAX_PATH_SENSITIVE_ALTERNATIVES + 1
    );
    assert!(state
        .collection_slots
        .entries()
        .iter()
        .all(|entry| { entry.state == CollectionSlotState::MaybeInitialized(Some(ty)) }));
}

#[test]
fn dropping_every_slot_keeps_the_owner_distinct_from_an_absent_storage() {
    use crate::resource::collection_slot_lifecycle::CollectionSlotState;
    use crate::resource::model::{PlaceProjection, ResourceOffset};

    let ty = TypeCtx::new().i32();
    let result = Place::local(String::from("result"), ty);
    let first = result.clone()
        .with_projection(PlaceProjection::StorageOffset(ResourceOffset::Known(0)), ty)
        .with_projection(PlaceProjection::Deref, ty);
    let empty = empty_resource_check_state();
    let mut dropped = empty.clone();
    dropped.collection_slots.set_slot_state(&first, CollectionSlotState::Dropped(ty));
    let mut live = empty.clone();
    live.collection_slots.set_slot_state(&first, CollectionSlotState::Initialized(ty));
    let alternatives = vec![empty.clone(), dropped.clone(), live.clone(), empty, dropped, live];
    let joined = ResourcePathAlternatives::from_states_preserving_result_variants(
        alternatives, &result,
    ).into_feasible_states().unwrap();
    assert_eq!(joined.len(), 3);
    assert_eq!(joined[0].collection_slots.state(&first), CollectionSlotState::Uninitialized);
    assert_eq!(joined[1].collection_slots.state(&first), CollectionSlotState::Dropped(ty));
    assert_eq!(joined[2].collection_slots.state(&first), CollectionSlotState::Initialized(ty));
}

#[test]
fn a_return_variant_preserves_each_distinct_live_prefix_after_tail_removal() {
    use crate::resource::collection_slot_lifecycle::CollectionSlotState;
    use crate::resource::model::{PlaceProjection, ResourceOffset};

    let ty = TypeCtx::new().i32();
    let result = Place::local(String::from("result"), ty);
    let length = result.clone().with_projection(
        PlaceProjection::Field { index: 0, offset_bytes: 0 }, ty,
    );
    let slot = |n: usize| result.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(n * 4)), ty,
    ).with_projection(PlaceProjection::Deref, ty);
    let make_path = |variant, count: usize| {
        let mut state = resource_check_state_with_result_variant(variant, &result);
        state.raw_aliases.set_i32_value(&length, count as i32);
        for index in 0..count {
            state.collection_slots.set_slot_state(&slot(index), CollectionSlotState::Initialized(ty));
        }
        state
    };
    let mut paths = Vec::new();
    for variant in [0, 1] {
        for length in [1, 2] {
            paths.push(make_path(variant, length));
            paths.push(make_path(variant, length));
        }
    }
    // 第 2 要素の生存と、初期化済みの長さが必ず同じ経路に属する。
    let joined = ResourcePathAlternatives::from_states_preserving_result_variants(
        paths.clone(), &result,
    ).into_feasible_states().unwrap();
    assert_eq!(joined.len(), 4);
    for (path, (variant, count)) in joined.iter().zip([
        ("Ok", 1), ("Ok", 2), ("Err", 1), ("Err", 2),
    ]) {
        assert_eq!(path.variant_initializations.concrete_variant(&result), Some(variant));
        assert_eq!(path.raw_aliases.i32_value(&length), Some(count));
        assert_eq!(path.collection_slots.state(&slot(0)), CollectionSlotState::Initialized(ty));
        let tail = if count == 1 {
            CollectionSlotState::Uninitialized
        } else {
            CollectionSlotState::Initialized(ty)
        };
        assert_eq!(path.collection_slots.state(&slot(1)), tail);
    }

    // 保持できる群の数を超えても、初期化していない末尾を有効にしない。
    paths.push(make_path(0, 3));
    assert!(live_slot_groups(&paths, Some(&result)).is_none());
    let fallback = ResourcePathAlternatives::from_states_preserving_result_variants(
        paths, &result,
    ).into_feasible_states().unwrap();
    assert_eq!(fallback.len(), 2);
    for path in fallback {
        assert_eq!(path.collection_slots.state(&slot(0)), CollectionSlotState::Initialized(ty));
        assert_eq!(path.collection_slots.state(&slot(1)), CollectionSlotState::MaybeInitialized(Some(ty)));
    }
}

#[test]
fn symbolic_slots_keep_variant_and_index_within_one_shared_budget() {
    use alloc::boxed::Box;
    use crate::resource::collection_slot_lifecycle::CollectionSlotState;
    use crate::resource::model::{PlaceProjection, ResourceOffset};

    let ty = TypeCtx::new().i32();
    let result = Place::local(String::from("value"), ty);
    let buffer = Place::local(String::from("buffer"), ty);
    let state = |variant, index| {
        let mut state = resource_check_state_with_result_variant(variant, &result);
        let slot = buffer.clone().with_projection(
            PlaceProjection::StorageOffset(ResourceOffset::ScaledSymbolic {
                place: Box::new(Place::local(format!("index{index}"), ty)),
                scale: 4,
            }),
            ty,
        ).with_projection(PlaceProjection::Deref, ty);
        state.collection_slots.set_slot_state(&slot, CollectionSlotState::Initialized(ty));
        state
    };
    let mut states = Vec::new();
    for index in 0..MAX_PATH_SENSITIVE_ALTERNATIVES / 2 {
        for variant in 0..2 {
            states.push(state(variant, index));
            states.push(state(variant, index));
        }
    }
    let joined = ResourcePathAlternatives::from_states_preserving_result_variants(
        states.clone(), &result,
    ).into_feasible_states().unwrap();
    assert_eq!(joined.len(), MAX_PATH_SENSITIVE_ALTERNATIVES);
    for path in &joined {
        assert!(path.variant_initializations.concrete_variant(&result).is_some());
        assert_eq!(path.collection_slots.entries().len(), 1);
        assert_eq!(path.collection_slots.entries()[0].state, CollectionSlotState::Initialized(ty));
    }
    states.push(state(0, MAX_PATH_SENSITIVE_ALTERNATIVES));
    assert!(live_slot_groups(&states, Some(&result)).is_none());
    let fallback = ResourcePathAlternatives::from_states_preserving_result_variants(
        states, &result,
    ).into_feasible_states().unwrap();
    assert_eq!(fallback.len(), 2);
    for path in fallback {
        assert!(path.collection_slots.entries().iter().all(|entry| {
            matches!(entry.state, CollectionSlotState::MaybeInitialized(_))
        }));
    }
}

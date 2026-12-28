use alloc::vec;

use super::super::model::{OwnerStorageExtent, ResourceFunctionValueKind, StorageOrigin};
use super::super::owner_variant::PendingVariantOwnerConsumption;
use super::super::summary::OwnerReturnSummaryIndex;
use super::tests::empty_match_state;
use super::*;
use crate::span::FileId;
use crate::types::TypeCtx;

fn seeded_state(types: &TypeCtx, reserved: &Place) -> OwnerMatchPathState {
    let mut state = empty_match_state();
    let owner = Place::local("owner".into(), reserved.ty);
    let addr = Place::local("address".into(), types.i32());
    state.owners.allocate(&owner);
    state.function_aliases.set_alias(
        &Place::local("callback".into(), types.unit()),
        crate::function_identity::FunctionValueIdentity::new(
            "callback".into(),
            None,
            types.unit(),
            crate::ast::Effect::Pure,
            vec![],
        ),
        ResourceFunctionValueKind::Plain,
    );
    state.raw_aliases.mark(&addr);
    state.raw_views.mark_non_owning(&addr);
    state.storage_origins.mark_owned(&owner);
    state.pending_reallocs.mark(
        &owner,
        &owner,
        &Place::local("realloc".into(), types.i32()),
        OwnerStorageExtent::Unknown,
        vec![],
    );
    state.variant_owner_effects.consumptions.push(PendingVariantOwnerConsumption {
        result: Place::local("result".into(), types.unit()),
        variant: "Ok".into(),
        arg: reserved.clone(),
        suffix: vec![],
        ty: reserved.ty,
        extent: None,
    });
    state
}

fn merge_reference(
    engine: &mut ResourceOwnerCheckEngine<'_>,
    state: &mut OwnerMatchPathState,
    paths: OwnerMatchPathStates<'_>,
    span: Span,
) {
    merge_match_path_states(
        engine,
        span,
        &mut state.owners,
        &mut state.function_aliases,
        &mut state.raw_aliases,
        &mut state.raw_views,
        &mut state.storage_origins,
        &mut state.pending_reallocs,
        &mut state.variant_owner_effects,
        paths,
    );
}

#[test]
fn branch_and_loop_preserve_cloned_path_states_and_diagnostic_order() {
    let mut types = TypeCtx::new();
    let reserved = Place::local("reserved".into(), types.box_ty(types.unit()));
    let initial = seeded_state(&types, &reserved);
    let summaries = OwnerReturnSummaryIndex::new(&[]);
    let engine = || ResourceOwnerCheckEngine {
        function: "split",
        types: &types,
        summaries: &summaries,
        diagnostics: vec![],
        deferred: Default::default(),
        owner_extent_requirements: vec![],
        memory_span_requirements: vec![],
        params: &[],
        owner_leaf_projection_cache: Default::default(),
    };
    let span = Span::empty(FileId(0), 0);
    let ops = |name: &str, pos| {
        let target = Place::local(name.into(), reserved.ty);
        let span = Span::empty(FileId(0), pos);
        vec![
            ResourceOp::Move {
                source: reserved.clone(),
                output: target.clone(),
                span,
            },
            ResourceOp::StorageOrigin { target, origin: StorageOrigin::Owned, span },
        ]
    };
    let first = ops("first", 1);
    let second = ops("second", 2);
    let output = Place::local("output".into(), types.unit());
    let value = Place::local("value".into(), types.unit());
    let never = Place::local("never".into(), types.never());

    for left in [&value, &never] {
        for right in [&value, &never] {
            let (mut reference, mut actual) = (engine(), engine());
            let (mut expected, mut state) = (initial.clone(), initial.clone());
            let (mut then_path, mut else_path) = (initial.clone(), initial.clone());
            reference.check_path_ops(&mut then_path, &first);
            reference.check_path_ops(&mut else_path, &second);
            let mut paths = OwnerMatchPathStates::default();
            if reference.finalize_branch_path(&mut then_path, &output, left, span) {
                paths.push(then_path);
            }
            if reference.finalize_branch_path(&mut else_path, &output, right, span) {
                paths.push(else_path);
            }
            merge_reference(&mut reference, &mut expected, paths, span);
            actual.check_branch(
                &mut state.owners,
                &mut state.function_aliases,
                &mut state.raw_aliases,
                &mut state.raw_views,
                &mut state.storage_origins,
                &mut state.pending_reallocs,
                &mut state.variant_owner_effects,
                &output,
                None,
                &first,
                left,
                &second,
                right,
                span,
            );
            assert_eq!(actual.diagnostics.len(), 2);
            assert_eq!(actual.match_oracle_snapshot(), reference.match_oracle_snapshot());
            assert_eq!(state.oracle_snapshot(), expected.oracle_snapshot());
        }
    }

    let (mut reference, mut actual) = (engine(), engine());
    let (mut expected, mut state) = (initial.clone(), initial.clone());
    let mut body = initial;
    reference.check_path_ops(&mut body, &first);
    let mut paths = OwnerMatchPathStates::default();
    paths.push(body.clone());
    reference.check_path_ops(&mut body, &second);
    paths.push(body);
    merge_reference(&mut reference, &mut expected, paths, span);
    actual.check_loop(
        &mut state.owners,
        &mut state.function_aliases,
        &mut state.raw_aliases,
        &mut state.raw_views,
        &mut state.storage_origins,
        &mut state.pending_reallocs,
        &mut state.variant_owner_effects,
        &first,
        None,
        &second,
        span,
    );
    assert_eq!(actual.diagnostics.len(), 2);
    assert_eq!(actual.match_oracle_snapshot(), reference.match_oracle_snapshot());
    assert_eq!(state.oracle_snapshot(), expected.oracle_snapshot());
}

#[test]
fn only_the_result_temporary_survives_the_end_of_a_branch_or_match() {
    use super::super::model::{PlaceProjection, ResourceId};
    use super::super::owner_variant::{PendingVariantOwnerReturn, PendingVariantOwnerReturnSource};
    use crate::types::{EnumVariantInfo, TypeKind};

    let mut types = TypeCtx::new();
    let owner = types.box_ty(types.unit());
    let event = types.register_named(
        "Event".into(),
        TypeKind::Enum {
            is_linear: false,
            name: "Event".into(),
            type_params: vec![],
            variants: vec![
                EnumVariantInfo { name: "Data".into(), payload: Some(owner) },
                EnumVariantInfo { name: "Closed".into(), payload: None },
            ],
        },
    );
    let summaries = OwnerReturnSummaryIndex::new(&[]);
    let span = Span::empty(FileId(0), 0);
    let condition = Place::local("condition".into(), types.bool());
    let input = Place::temporary(ResourceId(0), event);
    let empty = Place::temporary(ResourceId(1), event);
    let output = Place::temporary(ResourceId(2), event);
    let arm = |case, value: &Place| ResourceMatchArm {
        pattern: ResourceMatchPattern::BoolLiteral(case),
        bind_local: None,
        bind_source_name: None,
        bind_mode: None,
        ops: vec![],
        value: value.clone(),
        span,
    };
    for other in [&input, &empty] {
        for op in [
            ResourceOp::Branch {
                output: output.clone(),
                condition: condition.clone(),
                condition_fact: None,
                then_ops: vec![],
                then_value: input.clone(),
                else_ops: vec![],
                else_value: other.clone(),
                span,
            },
            ResourceOp::Match {
                output: output.clone(),
                scrutinee: condition.clone(),
                scrutinee_is_borrow_target: false,
                arms: vec![arm(true, &input), arm(false, other)],
                span,
            },
        ] {
            let mut engine = ResourceOwnerCheckEngine {
                function: "conditional_owner",
                types: &types,
                summaries: &summaries,
                diagnostics: vec![],
                deferred: Default::default(),
                owner_extent_requirements: vec![],
                memory_span_requirements: vec![],
                params: &[],
                owner_leaf_projection_cache: Default::default(),
            };
            let mut state = empty_match_state();
            state.variant_owner_effects.returns.push(PendingVariantOwnerReturn {
                result: input.clone(),
                variant: "Data".into(),
                returns_payload: false,
                target_suffix: vec![PlaceProjection::EnumPayload { variant: "Data".into() }],
                target_ty: owner,
                source_condition: None,
                source: PendingVariantOwnerReturnSource::Fresh { extent: OwnerStorageExtent::Unknown },
            });
            engine.check_path_ops(&mut state, core::slice::from_ref(&op));
            let same = other == &input;
            assert_eq!(state.variant_owner_effects.has_result_effects(&output), same);
            assert_eq!(state.owners.has_transferable_owner(&output), !same);
            assert!(!state.owners.has_transferable_owner(&input));
            assert!(!state.variant_owner_effects.has_result_effects(&input));
            assert!(engine.diagnostics.is_empty(), "{:?}", engine.diagnostics);
        }
    }
}

extern crate alloc;

use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::Effect;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::collection_slot_lifecycle::{CollectionSlotLifecycleEvent as Event, CollectionSlotReplacement};
use super::collection_slot_summary_build_transform_range_tests::{
    transform_fixture, TransformRangeLoopShape,
};
use super::initialized_summary_build::compute_raw_cell_initialization_function_summaries;
use super::model::{
    EffectOp, Place, PlaceProjection, RawMemoryOp, ResourceBlock, ResourceBlockId, ResourceCallTarget,
    ResourceConditionFact, ResourceExprKind, ResourceFunction, ResourceId, ResourceLocal, ResourceModule, ResourceOffset,
    ResourceOp, ResourceTerminator,
};
use super::place_utils::raw_memory_cell_place;

fn element(types: &mut TypeCtx, name: &str) -> TypeId {
    let ty = types.register_named(
        name.to_string(),
        TypeKind::Struct {
            name: name.to_string(),
            type_params: vec![],
            fields: vec![types.i32()],
            field_names: vec!["value".to_string()],
        },
    );
    types.register_drop_impl_target(ty);
    ty
}

fn access(types: &TypeCtx, base: &Place, ops: Vec<ResourceOp>) -> ResourceFunction {
    let span = Span::dummy();
    ResourceFunction {
        name: "access".to_string(),
        origin_name: "access".to_string(),
        type_params: Vec::new(),
        params: vec![ResourceLocal {
            name: "storage".to_string(),
            ty: base.ty,
            mutable: false,
            place: base.clone(),
        }],
        result: types.unit(),
        effect: Effect::Pure,
        entry_block: ResourceBlockId(0),
        blocks: vec![ResourceBlock {
            id: ResourceBlockId(0),
            ops,
            terminator: ResourceTerminator::Return { value: None, span },
            span,
        }],
        span,
    }
}

fn reads(types: &TypeCtx, base: &Place, ops: Vec<ResourceOp>, callee: Option<ResourceFunction>) -> usize {
    let mut functions = vec![access(types, base, ops)];
    functions.extend(callee);
    let module = ResourceModule {
        functions,
        entry: None,
        string_literals: Vec::new(),
    };
    compute_raw_cell_initialization_function_summaries(&module, types, &[], &[], None, None)
        .iter()
        .filter(|summary| summary.function == "access")
        .map(|summary| summary.variant_required_param_cells.len())
        .sum()
}

#[test]
fn only_the_load_used_by_the_slot_proof_is_discharged() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.unit());
    types.register_copy_impl_target(types.i32());
    types.register_copy_impl_target(types.bool());
    let ty = element(&mut types, "Element");
    let other_ty = element(&mut types, "Other");
    let span = Span::dummy();
    let base = Place::local("storage".to_string(), types.i32());
    let loaded = Place::temporary(ResourceId(1), ty);
    let load = ResourceOp::RawMemory {
        operation: RawMemoryOp::Load,
        output: loaded.clone(),
        args: vec![base.clone()],
        span,
    };
    let event = |address: &Place, ty, event| ResourceOp::CollectionSlotLifecycle {
        target: raw_memory_cell_place(address, ty),
        event,
        span,
    };
    let move_out = event(&base, ty, Event::MoveOut { expected_ty: ty });
    let drop_slot = event(&base, ty, Event::DropInitialized { expected_ty: ty });
    let replace = event(&base, ty, Event::ReplaceInitialized {
        old_ty: ty,
        new_ty: ty,
        old_owner: CollectionSlotReplacement::ReturnOldOwner,
    });
    let count = |ops| reads(&types, &base, ops, None);
    assert_eq!(count(vec![load.clone()]), 1);
    assert_eq!(count(vec![load.clone(), move_out.clone()]), 0);
    // Copy の要素では所有権の移転を検査しない。移動の記録だけで
    // 直前の生の読み出しに必要な初期化の証明を省略してはならない。
    let scalar = types.i32();
    let read_scalar = ResourceOp::RawMemory {
        operation: RawMemoryOp::Load,
        output: Place::temporary(ResourceId(8), scalar),
        args: vec![base.clone()],
        span,
    };
    let take_scalar = event(&base, scalar, Event::MoveOut { expected_ty: scalar });
    assert_eq!(count(vec![read_scalar, take_scalar]), 1);
    // 同一の出力、位置、型、ソース範囲を持つ命令でも、先行する読み出しの条件は残す。
    assert_eq!(count(vec![load.clone(), load.clone(), move_out.clone()]), 1);
    assert_eq!(count(vec![load.clone(), move_out.clone(), load.clone()]), 1);
    let adjacent = base.clone().with_projection(
        PlaceProjection::StorageOffset(ResourceOffset::Known(4)),
        base.ty,
    );
    let other_slot = event(&adjacent, ty, Event::MoveOut { expected_ty: ty });
    let other_type = event(&base, other_ty, Event::MoveOut { expected_ty: other_ty });
    let borrow = event(&base, ty, Event::BorrowRead { expected_ty: ty });
    for unrelated in [other_slot, other_type, borrow, drop_slot.clone(), replace.clone()] {
        assert_eq!(count(vec![load.clone(), unrelated]), 1);
    }
    let drop_value = ResourceOp::Drop { place: loaded, span };
    assert_eq!(count(vec![load.clone(), drop_value, drop_slot]), 0);
    let value = Place::temporary(ResourceId(2), ty);
    let init = ResourceOp::Expr { kind: ResourceExprKind::Literal, output: value.clone(), ty, span };
    let store = ResourceOp::RawMemory {
        operation: RawMemoryOp::Store,
        output: Place::temporary(ResourceId(3), types.unit()),
        args: vec![base.clone(), value],
        span,
    };
    assert_eq!(count(vec![load.clone(), init, store, replace]), 0);

    let branch = ResourceOp::Branch {
        output: Place::temporary(ResourceId(4), types.unit()),
        condition: Place::temporary(ResourceId(5), types.bool()),
        condition_fact: None,
        then_ops: vec![move_out],
        then_value: Place::temporary(ResourceId(6), types.unit()),
        else_ops: vec![],
        else_value: Place::temporary(ResourceId(7), types.unit()),
        span,
    };
    assert_eq!(count(vec![load, branch]), 1);
}

#[test]
fn only_a_single_direct_load_and_its_matching_call_share_the_proof() {
    let mut types = TypeCtx::new();
    types.set_copy_trait_enabled(true);
    types.register_copy_impl_target(types.unit());
    types.register_copy_impl_target(types.i32());
    let ty = element(&mut types, "Element");
    let base = Place::local("storage".to_string(), types.i32());
    let span = Span::dummy();
    let result = Place::temporary(ResourceId(1), ty);
    let load = ResourceOp::RawMemory {
        operation: RawMemoryOp::Load,
        output: result.clone(),
        args: vec![base.clone()],
        span,
    };
    let mut callee = access(&types, &base, vec![load.clone()]);
    callee.name = "fetch".to_string();
    callee.origin_name = callee.name.clone();
    callee.result = ty;
    callee.blocks[0].terminator = ResourceTerminator::Return { value: Some(result.clone()), span };
    let call = ResourceOp::Call {
        target: ResourceCallTarget::User {
            name: callee.name.clone(),
            type_args: Vec::new(),
            scalar: None,
            non_owning_address_view: false,
        },
        args: vec![base.clone()],
        output: result,
        effect: EffectOp::UnsafeMemory { operation: RawMemoryOp::Load },
        span,
    };
    let event = ResourceOp::CollectionSlotLifecycle {
        target: raw_memory_cell_place(&base, ty),
        event: Event::MoveOut { expected_ty: ty },
        span,
    };
    let count = |call, callee| {
        reads(&types, &base, vec![call, load.clone(), event.clone()], Some(callee))
    };
    assert_eq!(count(call.clone(), callee.clone()), 0);
    let mut other_output = call.clone();
    if let ResourceOp::Call { output, .. } = &mut other_output {
        *output = Place::temporary(ResourceId(2), ty);
    }
    assert_eq!(count(other_output, callee.clone()), 1);
    let mut other_span = call.clone();
    if let ResourceOp::Call { span, .. } = &mut other_span {
        *span = Span::new(crate::span::FileId(2), 4, 7);
    }
    assert_eq!(count(other_span, callee.clone()), 1);
    callee.blocks[0].ops.push(load.clone());
    assert_eq!(count(call, callee), 1);
}

fn transform_reads(
    shape: TransformRangeLoopShape,
    modify: impl FnOnce(&mut ResourceFunction),
) -> usize {
    let (types, mut function, _, _) = transform_fixture(shape);
    modify(&mut function);
    let module = ResourceModule {
        functions: vec![function],
        entry: None,
        string_literals: Vec::new(),
    };
    compute_raw_cell_initialization_function_summaries(&module, &types, &[], &[], None, None)
        .iter()
        .flat_map(|summary| &summary.variant_required_param_cells)
        .filter(|read| read.param_index == 0)
        .count()
}

fn transform_loop(function: &mut ResourceFunction) -> (&mut Option<ResourceConditionFact>, &mut Vec<ResourceOp>) {
    function.blocks[0].ops.iter_mut().find_map(|op| match op {
        ResourceOp::Loop { condition_fact, body_ops, .. } => Some((condition_fact, body_ops)),
        _ => None,
    }).expect("missing loop")
}

#[test]
fn a_transform_must_cover_the_input_once_and_store_adjacent_values() {
    use TransformRangeLoopShape::ValidStoreAndDiscard;
    let early_exit = transform_reads(ValidStoreAndDiscard, |function| {
        let (condition, _) = transform_loop(function);
        let comparison = condition.take().unwrap();
        *condition = Some(ResourceConditionFact::All(vec![
            comparison, ResourceConditionFact::Unknown,
        ]));
    });
    assert_eq!(early_exit, 1);
    let double_step = transform_reads(ValidStoreAndDiscard, |function| {
        let (_, body) = transform_loop(function);
        let increment = body[2..].to_vec();
        let ResourceOp::Branch { else_ops, .. } = &mut body[1] else { panic!("missing branch") };
        else_ops.extend(increment);
    });
    assert_eq!(double_step, 1);
    let changed_limit = transform_reads(ValidStoreAndDiscard, |function| {
        function.params[1].mutable = true;
        let limit = function.params[1].place.clone();
        let (_, body) = transform_loop(function);
        let ResourceOp::Branch { else_ops, .. } = &mut body[1] else { panic!("missing branch") };
        let value = Place::temporary(ResourceId(2001), limit.ty);
        let span = Span::dummy();
        else_ops.push(ResourceOp::Expr {
            kind: ResourceExprKind::LiteralI32(0),
            output: value.clone(),
            ty: limit.ty,
            span,
        });
        else_ops.push(ResourceOp::Assign { target: limit, value, span });
    });
    assert_eq!(changed_limit, 1);
    let wrong_stride = transform_reads(ValidStoreAndDiscard, |function| {
        let (_, body) = transform_loop(function);
        let ResourceOp::Branch { then_ops, .. } = &mut body[1] else { panic!("missing branch") };
        let ResourceOp::RawMemory { args, .. } = &mut then_ops[0] else { panic!("missing store") };
        let PlaceProjection::StorageOffset(ResourceOffset::ScaledSymbolic { scale, .. }) =
            &mut args[0].projections[0] else { panic!("missing offset") };
        *scale *= 2;
    });
    assert_eq!(wrong_stride, 1);
}

#[test]
fn transform_reads_require_the_matching_move_store_and_drop_proofs() {
    use TransformRangeLoopShape::*;
    assert_eq!(transform_reads(ValidStoreAndDiscard, |_| {}), 0);
    // 出力の長さが局所変数なら入力の消費だけを要約できる。
    let local = transform_reads(ValidStoreAndDiscard, |function| {
        let count = function.params.pop().unwrap();
        for op in &mut function.blocks[0].ops {
            if let ResourceOp::Assign { target, value, span } = op {
                if *target == count.place {
                    *op = ResourceOp::DeclareLocal {
                        place: count.place,
                        source_name: count.name,
                        mutable: true,
                        initializer: Some(value.clone()),
                        span: *span,
                    };
                    return;
                }
            }
        }
        panic!("missing output length initializer");
    });
    assert_eq!(local, 0);
    for shape in [MissingDiscardDrop, MissingOutputStore, UnknownOutputStart, BranchWrappedMarker] {
        assert_eq!(transform_reads(shape, |_| {}), 1);
    }
    let different_storage = transform_reads(ValidStoreAndDiscard, |function| {
        let Some(ResourceOp::CollectionSlotTransformRange {
            source_storage, output_storage, ..
        }) = function.blocks[0].ops.last_mut() else { panic!("missing range") };
        *source_storage = output_storage.clone();
    });
    assert_eq!(different_storage, 1);
    let different_count = transform_reads(ValidStoreAndDiscard, |function| {
        let Some(ResourceOp::CollectionSlotTransformRange {
            source_initialized_count, output_initialized_count, ..
        }) = function.blocks[0].ops.last_mut() else { panic!("missing range") };
        *source_initialized_count = output_initialized_count.clone();
    });
    assert_eq!(different_count, 1);
}

#[test]
fn a_transform_cannot_certify_an_additional_read() {
    use TransformRangeLoopShape::ValidStoreAndDiscard;
    for inside in [true, false] {
        let reads = transform_reads(ValidStoreAndDiscard, |function| {
            let (_, body) = transform_loop(function);
            let mut load = body[0].clone();
            if inside {
                body.insert(0, load);
            } else {
                let ResourceOp::RawMemory { args, output, .. } = &mut load
                    else { panic!("missing load") };
                args[0] = function.params[0].place.clone();
                *output = Place::temporary(ResourceId(2000), output.ty);
                function.blocks[0].ops.insert(0, load);
            }
        });
        assert!(reads > 0);
    }
}

use super::*;
use alloc::string::ToString;

use crate::effects::{RawBodyMemoryOp, RawMemoryOp, WasmRawBodyMemoryOp};
use crate::resource::model::{
    PlaceProjection, RawAddressViewKind, RawBodyKind, ResourceLocal, ResourceOffset, ResourceScalar,
};
use crate::scalar_primitives::I32ArithmeticPrimitive;
use crate::source_map::{SourceCapabilities, SourceCapabilitySpan, SourceCapabilityUseSite};

#[test]
fn checked_allocator_operations_qualify_without_a_user_entry() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(check_allocator)
        .unwrap()
        .join()
        .unwrap();
}

fn check_allocator() {
    let root = Path::new("/stdlib");
    let files = Path::new(env!("CARGO_MANIFEST_DIR")).join("../stdlib");
    let mut loader = Loader::new(root.to_path_buf());
    let loaded = loader.load_inline_with_provider(
        PathBuf::from("/library.nepl"),
        String::from("#target std\n#import \"core/mem/allocator\" as *\n"),
        &mut |path| {
            let relative = path.strip_prefix(root).expect("an embedded library file");
            std::fs::read_to_string(files.join(relative))
                .map_err(|e| LoaderError::Io(e.to_string()))
        },
    ).unwrap();
    let bytes = ResourceSummaryValueCache::build_bundled_initialized_checks(
        &loaded.module, &loaded.source_map, 7,
    ).expect("all checks completed").expect("the library has scalar operations");
    let bundle = Bundle::decode(&bytes).unwrap();
    let mut names = Vec::new();
    for (path, file) in &bundle.files {
        let relative = Path::new(path).strip_prefix(root).unwrap();
        let text = std::fs::read_to_string(files.join(relative)).unwrap();
        for &(start, end) in file.records.keys() {
            names.push(String::from(&text[start as usize..end as usize]));
        }
    }
    for expected in [
        "align8", "mem_block_end", "free_list_coalesce_next", "free_list_coalesce_prev",
        "extension_start", "alloc_raw", "dealloc_raw",
    ] {
        assert!(names.iter().any(|name| name == expected), "missing {expected} in {names:?}");
    }
}

fn capability_map(call: Option<RawMemoryOp>, body: Option<WasmRawBodyMemoryOp>) -> SourceMap {
    let mut caps = SourceCapabilities::none();
    if let Some(operation) = call {
        caps.insert_use_site(SourceCapabilityUseSite::RawMemoryOperationBoundary {
            operation,
            span: SourceCapabilitySpan::from_span(Span::new(FileId(0), 16, 20)),
        });
    }
    if let Some(operation) = body {
        caps.insert_use_site(SourceCapabilityUseSite::RawBodyMemoryOperationBoundary {
            operation: RawBodyMemoryOp::Wasm(operation),
            span: SourceCapabilitySpan::from_span(Span::new(FileId(0), 1, 9)),
        });
    }
    let mut map = SourceMap::new();
    map.add_with_capabilities(PATH, String::from(LIB), caps);
    map
}

fn fixture(types: &TypeCtx, scalar: Option<I32ArithmeticPrimitive>) -> ResourceModule {
    let mut callee = literal(types);
    let mut caller = literal(types);
    let ty = types.i32();
    let value = Place::temporary(ResourceId(4), ty);
    let span = Span::new(FileId(0), 16, 20);
    let effect = if scalar.is_some() {
        EffectOp::UserCall { name: callee.name.clone(), effect: Effect::Pure }
    } else {
        EffectOp::UnsafeMemory { operation: RawMemoryOp::Load }
    };
    let mut args = vec![Place::temporary(ResourceId(1), ty)];
    if scalar.is_some() {
        args.push(Place::temporary(ResourceId(2), ty));
    }
    for name in ["p", "q"].into_iter().take(args.len()) {
        callee.params.push(ResourceLocal {
            name: name.into(), ty, mutable: false, place: Place::local(name.into(), ty),
        });
    }
    callee.blocks[0].ops.clear();
    callee.blocks[0].terminator = ResourceTerminator::RawBody {
        kind: RawBodyKind::Wasm,
        span: callee.span,
    };
    caller.name = "caller".into();
    caller.origin_name = caller.name.clone();
    caller.span = span;
    let block = &mut caller.blocks[0];
    block.span = span;
    block.terminator = ResourceTerminator::Return { value: Some(value.clone()), span };
    block.ops.clear();
    for (i, arg) in args.iter().enumerate() {
        block.ops.push(ResourceOp::Expr {
            kind: ResourceExprKind::LiteralI32(i as i32 + 1),
            output: arg.clone(), ty, span,
        });
    }
    block.ops.push(ResourceOp::CallEffect { effect: effect.clone(), span });
    block.ops.push(ResourceOp::Call {
        output: value.clone(),
        target: ResourceCallTarget::User {
            name: callee.name.clone(), type_args: Vec::new(), scalar: scalar.map(ResourceScalar::Arithmetic),
            non_owning_address_view: false,
        },
        args: args.clone(),
        effect,
        span,
    });
    let result = ResourceOp::Expr {
        kind: ResourceExprKind::Call, output: value.clone(), ty, span,
    };
    if scalar.is_some() {
        block.ops.push(ResourceOp::RawAddressView {
            source: args[0].clone().with_projection(
                PlaceProjection::StorageOffset(ResourceOffset::Known(2)), ty,
            ),
            target: value, kind: RawAddressViewKind::Offset, span,
        });
    } else {
        block.ops.push(ResourceOp::RawMemory {
            operation: RawMemoryOp::Load, output: value, args, span,
        });
        block.ops.push(result.clone());
    }
    block.ops.push(result);
    ResourceModule {
        functions: vec![caller, callee], entry: None, string_literals: Vec::new(),
    }
}

fn caller_body(types: &TypeCtx, map: &SourceMap, module: &ResourceModule) -> Option<Vec<u8>> {
    let context = ResourceSummaryValueCacheContext::from_source_map(7, map).unwrap();
    dependencies::checked(
        &context, map, module, types, |_, _| Some(()), |(), body| Some(body),
    ).remove(0)
}

#[test]
fn both_operation_proofs_and_the_selected_declaration_are_required() {
    let types = TypeCtx::new();
    let base = fixture(&types, None);
    let call = Some(RawMemoryOp::Load);
    let wasm = Some(WasmRawBodyMemoryOp::Load);
    let complete = capability_map(call, wasm);
    assert!(caller_body(&types, &complete, &base).is_some());
    for (op, body) in [
        (None, wasm),
        (call, None),
        (Some(RawMemoryOp::Store), wasm),
        (call, Some(WasmRawBodyMemoryOp::Store)),
    ] {
        assert!(caller_body(&types, &capability_map(op, body), &base).is_none());
    }
    let mut other = base.clone();
    other.functions[1].span.start += 1;
    assert!(caller_body(&types, &complete, &other).is_none());
    other.functions[1] = literal(&types);
    other.functions[1].params = base.functions[1].params.clone();
    assert!(caller_body(&types, &complete, &other).is_none());
}

#[test]
fn mismatched_effect_memory_operands_and_result_are_never_replayed() {
    let types = TypeCtx::new();
    let map = capability_map(Some(RawMemoryOp::Load), Some(WasmRawBodyMemoryOp::Load));
    let base = fixture(&types, None);
    let valid = caller_body(&types, &map, &base).unwrap();
    for change in 0..8 {
        let mut altered = base.clone();
        let ops = &mut altered.functions[0].blocks[0].ops;
        let ResourceOp::RawMemory { operation, args, output, span } = &mut ops[3] else { panic!() };
        match change {
            0 => *operation = RawMemoryOp::Store,
            1 => args.clear(),
            2 => *output = Place::temporary(ResourceId(1), types.i32()),
            3 => span.start += 1,
            4 => { ops.remove(1); }
            5 => { ops.remove(3); }
            6 => {
                let ResourceOp::Expr { ty, .. } = &mut ops[5] else { panic!() };
                *ty = types.bool();
            }
            _ => {
                for instruction in &mut ops[1..=2] {
                    match instruction {
                        ResourceOp::CallEffect { effect, .. } | ResourceOp::Call { effect, .. } => {
                            *effect = EffectOp::InternalAlloc { operation: RawMemoryOp::Load };
                        }
                        _ => panic!(),
                    }
                }
            }
        }
        assert_eq!(caller_body(&types, &map, &altered), None, "change {change}");
    }
    let mut changed = base;
    let ResourceOp::Expr { kind, .. } = &mut changed.functions[0].blocks[0].ops[0] else { panic!() };
    *kind = ResourceExprKind::LiteralI32(13);
    assert_ne!(caller_body(&types, &map, &changed), Some(valid));
}

#[test]
fn offset_views_identify_the_operand_and_the_exact_displacement() {
    let types = TypeCtx::new();
    let map = capability_map(None, None);
    let base = fixture(&types, Some(I32ArithmeticPrimitive::Add));
    let known = caller_body(&types, &map, &base).unwrap();
    let modified = |offset: ResourceOffset| {
        let mut altered = base.clone();
        let op = &mut altered.functions[0].blocks[0].ops[4];
        let ResourceOp::RawAddressView { source, .. } = op else { panic!() };
        source.projections[0] = PlaceProjection::StorageOffset(offset);
        caller_body(&types, &map, &altered)
    };
    assert_ne!(modified(ResourceOffset::Known(4)), Some(known.clone()));
    assert_ne!(modified(ResourceOffset::Unknown), Some(known.clone()));
    let symbol = |n| ResourceOffset::Symbolic {
        place: Box::new(Place::temporary(ResourceId(n), types.i32())),
    };
    assert_ne!(modified(symbol(2)).unwrap(), known);
    assert!(modified(symbol(3)).is_none());
    let mut changed = base;
    let ResourceOp::RawAddressView { kind, .. } = &mut changed.functions[0].blocks[0].ops[4]
        else { panic!() };
    *kind = RawAddressViewKind::NonOwningProjection;
    assert!(caller_body(&types, &map, &changed).is_none());
    let mul = fixture(&types, Some(I32ArithmeticPrimitive::Mul));
    assert!(caller_body(&types, &map, &mul).is_none());
}

#[test]
fn returned_offset_maps_parameters_without_sharing_temporary_numbers() {
    let types = TypeCtx::new();
    let map = capability_map(None, None);
    let ty = types.i32();
    let mut module = fixture(&types, Some(I32ArithmeticPrimitive::Add));
    let mut wrapper = module.functions[0].clone();
    wrapper.name = "wrapper".into();
    wrapper.origin_name = wrapper.name.clone();
    wrapper.span = Span::new(FileId(0), 25, 32);
    wrapper.params = module.functions[1].params.clone();
    let read = |n: usize| ResourceOp::Read {
        source: wrapper.params[n - 1].place.clone(),
        output: Place::temporary(ResourceId(n), ty),
        span: wrapper.span,
    };
    let symbol = |n| ResourceOffset::Symbolic {
        place: Box::new(Place::temporary(ResourceId(n), ty)),
    };
    let view = |root, offset| ResourceOp::RawAddressView {
        source: Place::temporary(ResourceId(root), ty).with_projection(
            PlaceProjection::StorageOffset(offset), ty,
        ),
        target: Place::temporary(ResourceId(4), ty),
        kind: RawAddressViewKind::Offset,
        span: Span::new(FileId(0), 16, 20),
    };
    wrapper.blocks[0].ops[0] = read(1);
    let mut caller = module.functions[0].clone();
    let ops = &mut caller.blocks[0].ops;
    let effect = EffectOp::UserCall { name: wrapper.name.clone(), effect: Effect::Pure };
    let ResourceOp::CallEffect { effect: marker, .. } = &mut ops[2] else { panic!() };
    *marker = effect.clone();
    let ResourceOp::Call { target, args, effect: call, .. } = &mut ops[3] else { panic!() };
    *call = effect;
    *target = ResourceCallTarget::User {
        name: wrapper.name.clone(), type_args: Vec::new(), scalar: None,
        non_owning_address_view: false,
    };
    args.swap(0, 1);
    ops[4] = view(2, ResourceOffset::Known(2));
    module.functions[0] = caller;
    module.functions.push(wrapper.clone());
    assert!(caller_body(&types, &map, &module).is_some());
    for altered in [view(1, ResourceOffset::Known(2)), view(2, ResourceOffset::Known(3))] {
        module.functions[0].blocks[0].ops[4] = altered;
        assert!(caller_body(&types, &map, &module).is_none());
    }

    module.functions[2].blocks[0].ops[1] = read(2);
    module.functions[2].blocks[0].ops[4] = view(1, symbol(2));
    module.functions[0].blocks[0].ops[4] = view(2, symbol(1));
    assert!(caller_body(&types, &map, &module).is_some());
    module.functions[0].blocks[0].ops[4] = view(2, symbol(2));
    assert!(caller_body(&types, &map, &module).is_none());

    // 同じ番号の一時変数があっても、呼び出し先の局所式からは変位を復元できない。
    module.functions[2].blocks[0].ops[1] = wrapper.blocks[0].ops[1].clone();
    module.functions[0].blocks[0].ops[4] = view(2, symbol(1));
    assert!(caller_body(&types, &map, &module).is_none());
    module.functions[0].blocks[0].ops[4] = view(2, ResourceOffset::Unknown);
    assert!(caller_body(&types, &map, &module).is_some());
    module.functions[2].blocks[0].terminator = ResourceTerminator::Return {
        value: Some(Place::temporary(ResourceId(1), ty)),
        span: wrapper.span,
    };
    assert!(caller_body(&types, &map, &module).is_none());
}

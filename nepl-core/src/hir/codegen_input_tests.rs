use super::HirExprKind::*;
use super::*;
use crate::effects::RawMemoryOp;
use crate::span::FileId;
use alloc::vec;

fn span() -> Span {
    Span::new(FileId(1), 2, 8)
}

fn expr(kind: HirExprKind) -> HirExpr {
    HirExpr {
        ty: TypeId(1),
        kind,
        span: span(),
    }
}

fn block(expr: HirExpr) -> HirBlock {
    HirBlock {
        lines: vec![HirLine {
            expr,
            drop_result: false,
        }],
        ty: TypeId(1),
        span: span(),
    }
}

fn function(kind: HirExprKind) -> HirFunction {
    HirFunction {
        doc: None,
        name: "f".into(),
        origin_name: "f".into(),
        raw_memory_op: None,
        func_ty: TypeId(2),
        params: vec![HirParam {
            name: "x".into(),
            ty: TypeId(1),
            mutable: false,
        }],
        result: TypeId(1),
        effect: Effect::Pure,
        body: HirBody::Block(block(expr(kind))),
        span: span(),
    }
}

fn different(a: &HirFunction, b: &HirFunction) {
    assert!(a.same_codegen_input(&a.clone()));
    assert!(b.same_codegen_input(&b.clone()));
    assert!(!a.same_codegen_input(b));
    assert!(!b.same_codegen_input(a));
}

#[test]
fn i64_immediates_compare_every_bit_and_the_operand_width() {
    different(
        &function(LiteralI64(1)),
        &function(LiteralI64(0x1_0000_0001)),
    );
    different(&function(LiteralI64(0)), &function(LiteralI64(i64::MIN)));
    different(&function(LiteralI64(-1)), &function(LiteralI32(-1)));
}

#[test]
fn floating_point_immediates_compare_every_bit_without_changing_partial_eq() {
    let positive = function(LiteralF32(0.0));
    let negative = function(LiteralF32(-0.0));
    assert_eq!(positive.body, negative.body);
    different(&positive, &negative);
    let nan = |bits| function(LiteralF32(f32::from_bits(bits)));
    let first = nan(0x7fc0_1234);
    assert_ne!(first.body, first.body);
    assert!(first.same_codegen_input(&nan(0x7fc0_1234)));
    for bits in [0x7fc0_1235, 0xffc0_1234, 0x7f80_1234] {
        different(&first, &nan(bits));
    }
}

#[test]
fn declaration_parameter_and_location_changes_invalidate_a_body() {
    let original = function(Var("x".into()));
    let edits: &[fn(&mut HirFunction)] = &[
        |f| f.doc = Some("doc".into()),
        |f| f.name.push('1'),
        |f| f.origin_name.push('1'),
        |f| f.raw_memory_op = Some(RawMemoryOp::Load),
        |f| f.func_ty = TypeId(4),
        |f| f.params.clear(),
        |f| f.params[0].name.push('1'),
        |f| f.params[0].ty = TypeId(3),
        |f| f.params[0].mutable = true,
        |f| f.result = TypeId(5),
        |f| f.effect = Effect::Impure,
        |f| f.span.file_id = FileId(2),
    ];
    for edit in edits {
        let mut changed = original.clone();
        edit(&mut changed);
        different(&original, &changed);
    }
    let edits: &[fn(&mut HirBlock)] = &[
        |b| b.ty = TypeId(2),
        |b| b.span.end += 1,
        |b| b.lines.clear(),
        |b| b.lines[0].drop_result = true,
        |b| b.lines[0].expr.ty = TypeId(2),
        |b| b.lines[0].expr.span.start += 1,
    ];
    for edit in edits {
        let mut changed = original.clone();
        let HirBody::Block(body) = &mut changed.body else {
            unreachable!()
        };
        edit(body);
        different(&original, &changed);
    }
}

fn arm(body: HirExpr) -> HirMatchArm {
    HirMatchArm {
        pattern: HirMatchPattern::Variant("Value".into()),
        bind_local: Some("x".into()),
        bind_ty: Some(TypeId(1)),
        bind_mode: Some(HirMatchBindMode::Owned),
        body,
    }
}

fn indirect(callee: HirExpr, args: Vec<HirExpr>) -> HirExprKind {
    CallIndirect {
        callee: Box::new(callee),
        params: vec![TypeId(1)],
        result: TypeId(1),
        effect: Effect::Pure,
        args,
    }
}

/// 一度に一つの子式だけを変更し、通常の等値比較では検出できない差を調べる。
fn enclosing_expressions(value: f32) -> Vec<HirExprKind> {
    let leaf = || expr(LiteralF32(value));
    let item = || Box::new(leaf());
    let unit = || Box::new(expr(Unit));
    vec![
        Call {
            callee: FuncRef::Builtin("f".into()),
            args: vec![expr(Unit), leaf()],
        },
        indirect(leaf(), vec![expr(Unit)]),
        indirect(expr(Unit), vec![leaf()]),
        If {
            cond: item(),
            then_branch: unit(),
            else_branch: unit(),
        },
        If {
            cond: unit(),
            then_branch: item(),
            else_branch: unit(),
        },
        If {
            cond: unit(),
            then_branch: unit(),
            else_branch: item(),
        },
        While {
            cond: item(),
            body: unit(),
        },
        While {
            cond: unit(),
            body: item(),
        },
        Match {
            scrutinee: item(),
            arms: vec![arm(expr(Unit))],
        },
        Match {
            scrutinee: unit(),
            arms: vec![arm(expr(Unit)), arm(leaf())],
        },
        EnumConstruct {
            name: "E".into(),
            variant: "V".into(),
            type_args: vec![],
            payload: Some(item()),
        },
        StructConstruct {
            name: "S".into(),
            type_args: vec![],
            fields: vec![expr(Unit), leaf()],
        },
        TupleConstruct {
            items: vec![expr(Unit), leaf()],
        },
        Block(block(leaf())),
        Let {
            name: "x".into(),
            mutable: true,
            value: item(),
        },
        Set {
            name: "x".into(),
            value: item(),
        },
        Intrinsic {
            name: "i".into(),
            type_args: vec![],
            args: vec![expr(Unit), leaf()],
        },
        AddrOf(item()),
        Deref(item()),
    ]
}

#[test]
fn bit_comparison_reaches_all_expression_children() {
    for (left, right) in enclosing_expressions(0.0)
        .into_iter()
        .zip(enclosing_expressions(-0.0))
    {
        assert_eq!(left, right);
        different(&function(left), &function(right));
    }
    for kind in enclosing_expressions(f32::from_bits(0x7fc0_0101)) {
        let f = function(kind);
        assert!(f.same_codegen_input(&f.clone()));
    }
}

#[test]
fn function_identity_call_contract_and_match_bindings_are_part_of_codegen() {
    let identity = FunctionValueIdentity::new(
        "f".into(),
        DefId::from_span(span()),
        TypeId(2),
        Effect::Pure,
        vec![TypeId(1)],
    );
    let value = function(FnValue(identity.clone()));
    different(&value, &function(MemoizedFunctionValue(identity.clone())));
    let edits: &[fn(&mut FunctionValueIdentity)] = &[
        |f| f.symbol.push('1'),
        |f| f.def_id = None,
        |f| f.function_ty = TypeId(3),
        |f| f.effect = Effect::Impure,
        |f| f.type_args.clear(),
    ];
    for edit in edits {
        let mut changed = identity.clone();
        edit(&mut changed);
        different(&value, &function(FnValue(changed.clone())));
        different(
            &function(MemoizedFunctionValue(identity.clone())),
            &function(MemoizedFunctionValue(changed)),
        );
    }

    let call = indirect(expr(FnValue(identity)), vec![expr(LiteralI32(1))]);
    for index in 0..4 {
        let mut changed = call.clone();
        let CallIndirect {
            params,
            result,
            effect,
            args,
            ..
        } = &mut changed
        else {
            unreachable!()
        };
        match index {
            0 => params.push(TypeId(5)),
            1 => *result = TypeId(4),
            2 => *effect = Effect::Impure,
            _ => args.clear(),
        }
        different(&function(call.clone()), &function(changed));
    }

    let original = arm(expr(Var("x".into())));
    let wrap = |arm| {
        function(Match {
            scrutinee: Box::new(expr(Unit)),
            arms: vec![arm],
        })
    };
    let edits: &[fn(&mut HirMatchArm)] = &[
        |a| a.pattern = HirMatchPattern::Wildcard,
        |a| a.bind_local = None,
        |a| a.bind_ty = Some(TypeId(9)),
        |a| a.bind_mode = Some(HirMatchBindMode::Borrowed { is_mut: true }),
    ];
    for edit in edits {
        let mut changed = original.clone();
        edit(&mut changed);
        different(&wrap(original.clone()), &wrap(changed));
    }
}

#[test]
fn direct_call_identity_arity_order_and_aggregate_labels_must_match() {
    let call = |callee, args| function(Call { callee, args });
    let callee = FuncRef::User("f".into(), vec![TypeId(3)], DefId::from_span(span()));
    let args = vec![expr(LiteralI32(1)), expr(LiteralI32(2))];
    let original = call(callee.clone(), args.clone());
    different(&original, &call(callee.clone(), vec![args[0].clone()]));
    different(
        &original,
        &call(callee, args.iter().cloned().rev().collect()),
    );
    different(
        &original,
        &call(
            FuncRef::User("f".into(), vec![TypeId(3)], None),
            args.clone(),
        ),
    );
    different(
        &original,
        &call(
            FuncRef::User("f".into(), vec![TypeId(2)], DefId::from_span(span())),
            args,
        ),
    );

    let variant = |name: &str, ty, payload| {
        function(EnumConstruct {
            name: "E".into(),
            variant: name.into(),
            type_args: vec![ty],
            payload,
        })
    };
    let base = variant("First", TypeId(1), None);
    different(&base, &variant("Last", TypeId(1), None));
    different(&base, &variant("First", TypeId(2), None));
    different(
        &base,
        &variant("First", TypeId(1), Some(Box::new(expr(Unit)))),
    );
    different(&function(LiteralStr(1)), &function(LiteralStr(2)));
    different(
        &function(Drop { name: "x".into() }),
        &function(Drop { name: "y".into() }),
    );
}

#[test]
fn raw_bodies_keep_backend_line_boundaries_and_spans() {
    let raw = |body| HirFunction {
        body,
        ..function(Unit)
    };
    let wasm = |lines, span| raw(HirBody::Wasm(WasmBlock { lines, span }));
    let llvm = |lines, span| raw(HirBody::LlvmIr(LlvmIrBlock { lines, span }));
    let lines = vec!["i32.const 1".into(), "drop".into()];
    let original = wasm(lines.clone(), span());
    different(&original, &wasm(vec![lines.join("\n")], span()));
    different(&original, &wasm(lines.clone(), Span::dummy()));
    different(&original, &llvm(lines, span()));
    different(
        &llvm(vec!["ret i32 1".into()], span()),
        &llvm(vec!["ret i32 2".into()], span()),
    );
}

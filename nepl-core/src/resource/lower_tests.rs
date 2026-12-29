use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::Effect;
use crate::hir::{
    FuncRef, HirBlock, HirBody, HirExpr, HirExprKind, HirFunction, HirLine, HirModule, HirParam,
};
use crate::resource::model::{PlaceProjection, ResourceCallTarget, ResourceOp};
use crate::source_map::CompilerMemoryType;
use crate::span::{FileId, Span};
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::lower_hir_module;

fn test_span() -> Span {
    Span::new(FileId(0), 0, 1)
}

fn literal_i32(ty: TypeId, value: i32) -> HirExpr {
    HirExpr {
        ty,
        kind: HirExprKind::LiteralI32(value),
        span: test_span(),
    }
}

fn literal_str(ty: TypeId, index: u32) -> HirExpr {
    HirExpr {
        ty,
        kind: HirExprKind::LiteralStr(index),
        span: test_span(),
    }
}

fn function_type(types: &mut TypeCtx, params: Vec<TypeId>, result: TypeId) -> TypeId {
    types.function(vec![], params, result, Effect::Pure)
}

fn wasm_binary(
    types: &mut TypeCtx,
    name: &str,
    input: TypeId,
    result: TypeId,
    instruction: &str,
) -> HirFunction {
    let parameter = |name: &str| HirParam {
        name: name.to_string(),
        ty: input,
        mutable: false,
    };
    HirFunction {
        doc: None,
        name: name.to_string(),
        origin_name: name.to_string(),
        raw_memory_op: None,
        func_ty: function_type(types, vec![input, input], result),
        params: vec![parameter("a"), parameter("b")],
        result,
        effect: Effect::Pure,
        body: HirBody::Wasm(crate::ast::WasmBlock {
            lines: vec![
                "local.get $a".to_string(),
                "local.get $b".to_string(),
                instruction.to_string(),
            ],
            span: test_span(),
        }),
        span: test_span(),
    }
}

fn binary_module(functions: Vec<HirFunction>) -> HirModule {
    HirModule {
        functions,
        entry: None,
        externs: vec![],
        string_literals: vec![],
        traits: vec![],
        impls: vec![],
    }
}

#[test]
fn i64_literals_keep_their_type_without_creating_i32_index_facts() {
    use super::{lower_expr_skeleton, LoweringContext, LoweringEnvironment, ResourceExprKind};
    use crate::backend_scalar_type::BackendScalarType;
    use crate::resource::HirDefinitionIndex;

    let mut types = TypeCtx::new();
    let ty = BackendScalarType::I64.type_id(&mut types);
    let module = binary_module(vec![]);
    let index = HirDefinitionIndex::new(&module, &types);
    let env = LoweringEnvironment::new(&index);
    let mut ctx = LoweringContext::new(&[]);
    for value in [1, 0x1_0000_0001, i64::MIN] {
        let expr = HirExpr {
            ty,
            kind: HirExprKind::LiteralI64(value),
            span: test_span(),
        };
        let mut ops = Vec::new();
        let output = lower_expr_skeleton(&expr, &mut ops, &mut ctx, &env);
        assert!(matches!(
            ops.as_slice(),
            [ResourceOp::Expr {
                kind: ResourceExprKind::Literal,
                ty: actual,
                output: place,
                ..
            }] if *actual == ty && *place == output
        ));
    }
}

#[test]
fn shared_definition_index_rechecks_changed_operations_and_detects_a_missing_call() {
    use crate::resource::{
        compare_hir_resource_lowering_typed, compare_hir_resource_with_index, lower_hir_with_index,
        HirDefinitionIndex, I32ArithmeticPrimitive, ResourceCoverageDiagnostic,
        ResourceCoverageKind, ResourceScalar,
    };
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "none")))]
    use crate::resource::hir_definition_index::INDEX_BUILDS;

    let mut types = TypeCtx::new();
    let ty = types.i32();
    let caller = HirFunction {
        doc: None,
        name: "caller".to_string(),
        origin_name: "caller".to_string(),
        raw_memory_op: None,
        func_ty: function_type(&mut types, vec![], ty),
        params: vec![],
        result: ty,
        effect: Effect::Pure,
        body: HirBody::Block(HirBlock {
            lines: vec![HirLine {
                expr: HirExpr {
                    ty,
                    kind: HirExprKind::Call {
                        callee: FuncRef::User("compute".to_string(), vec![], None),
                        args: vec![literal_i32(ty, 5), literal_i32(ty, 3)],
                    },
                    span: test_span(),
                },
                drop_result: false,
            }],
            ty,
            span: test_span(),
        }),
        span: test_span(),
    };
    for (instruction, expected) in [
        ("i32.add", I32ArithmeticPrimitive::Add),
        ("i32.sub", I32ArithmeticPrimitive::Sub),
    ] {
        let function = wasm_binary(&mut types, "compute", ty, ty, instruction);
        let module = binary_module(vec![function, caller.clone()]);
        let standalone = lower_hir_module(&module, &types);
        for omit in [false, true] {
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "none")))]
            let before = INDEX_BUILDS.get();
            let definitions = HirDefinitionIndex::new(&module, &types);
            let mut resource = lower_hir_with_index(&definitions);
            assert_eq!(resource, standalone);
            let ops = &mut resource.functions[1].blocks[0].ops;
            assert!(ops.iter().any(|op| matches!(
                op,
                ResourceOp::Call {
                    target: ResourceCallTarget::User {
                        scalar: Some(ResourceScalar::Arithmetic(actual)), ..
                    }, ..
                } if *actual == expected
            )));
            if omit {
                ops.retain(|op| !matches!(op, ResourceOp::Call { .. }));
            }
            let report = compare_hir_resource_with_index(definitions, &resource);
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "none")))]
            assert_eq!(INDEX_BUILDS.get() - before, 1);
            assert_eq!(report, compare_hir_resource_lowering_typed(&module, &resource, &types));
            if omit {
                assert!(report.diagnostics.iter().any(|diagnostic| matches!(
                    diagnostic,
                    ResourceCoverageDiagnostic::CountMismatch {
                        function, kind: ResourceCoverageKind::DirectCall, hir: 1, resource: 0, ..
                    } if function == "caller"
                )));
            } else {
                assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
            }
        }
    }
}

#[test]
fn shared_definition_index_keeps_colliding_function_effects_conservative() {
    let mut types = TypeCtx::new();
    let ty = types.i32();
    let pure = wasm_binary(&mut types, "combine", ty, ty, "i32.add");
    let mut impure = pure.clone();
    impure.effect = Effect::Impure;
    impure.func_ty = types.function(vec![], vec![ty, ty], ty, Effect::Impure);
    let function_ty = impure.func_ty;
    for order in [vec![pure.clone(), impure.clone()], vec![impure, pure]] {
        let module = binary_module(order);
        let definitions = super::HirDefinitionIndex::new(&module, &types);
        let env = super::LoweringEnvironment::new(&definitions);
        assert_eq!(env.function_effect("combine"), Effect::Impure);
        let value = env.known_function_value("combine", function_ty).unwrap();
        assert_eq!(value.effect, Effect::Impure);
        let callee = FuncRef::User("combine".to_string(), vec![], None);
        assert!(env.function(&callee).is_none());
    }
}

#[test]
fn binary_call_identity_requires_the_selected_definition_and_matching_types() {
    use crate::resolve::DefId;
    use crate::resource::{I32ArithmeticPrimitive, ResourceScalar};
    use super::super::scalar_definition::ScalarDefinitions;
    use crate::hir::selected_definitions::SelectedDefinitions;

    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let bool_ty = types.bool();
    let body = wasm_binary(&mut types, "add", i32_ty, i32_ty, "i32.sub");
    let args = [literal_i32(i32_ty, 5), literal_i32(i32_ty, 3)];
    let call = FuncRef::User("add".to_string(), vec![], DefId::from_span(test_span()));
    let module = binary_module(vec![body.clone()]);
    let definitions = ScalarDefinitions::new(&SelectedDefinitions::new(&module), &types);
    assert_eq!(
        definitions.operation(&call, &args, i32_ty, &types),
        Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Sub)),
    );
    let other = FuncRef::User(
        "add".to_string(),
        vec![],
        DefId::from_span(Span::new(FileId(1), 0, 1)),
    );
    assert_eq!(definitions.operation(&other, &args, i32_ty, &types), None);
    assert_eq!(definitions.operation(&call, &args, bool_ty, &types), None);
    assert_eq!(definitions.operation(&call, &args[..1], i32_ty, &types), None);
    let mut wrong_input = args.clone();
    wrong_input[0].ty = bool_ty;
    assert_eq!(definitions.operation(&call, &wrong_input, i32_ty, &types), None);
    let mut impure = body.clone();
    impure.effect = Effect::Impure;
    let reversed = wasm_binary(&mut types, "add", i32_ty, i32_ty, "i32.add");
    let bitwise = wasm_binary(&mut types, "add", i32_ty, i32_ty, "i32.and");
    let wrong_result = wasm_binary(&mut types, "add", i32_ty, i32_ty, "i32.lt_s");
    for functions in [
        vec![body.clone(), reversed.clone()],
        vec![reversed, body],
        vec![impure],
        vec![bitwise],
        vec![wrong_result],
    ] {
        let module = binary_module(functions);
        let definitions = ScalarDefinitions::new(&SelectedDefinitions::new(&module), &types);
        assert_eq!(definitions.operation(&call, &args, i32_ty, &types), None);
    }
}

#[test]
fn branches_restore_outer_names_and_keep_distinct_shadow_numbers() {
    use alloc::boxed::Box;
    use crate::hir::{HirMatchArm, HirMatchBindMode, HirMatchPattern};
    use crate::resource::model::Place;
    use crate::types::EnumVariantInfo;

    let mut types = TypeCtx::new();
    let integer = types.i32();
    let boolean = types.bool();
    let state = types.register_named("State".into(), TypeKind::Enum {
        name: "State".into(), type_params: Vec::new(), is_linear: false,
        variants: ["Left", "Right", "Empty"].into_iter().map(|name| EnumVariantInfo {
            name: name.into(), payload: (name != "Empty").then_some(integer),
        }).collect(),
    });
    let module = binary_module(vec![wasm_binary(&mut types, "x", integer, integer, "i32.add")]);
    let definitions = super::HirDefinitionIndex::new(&module, &types);
    let env = super::LoweringEnvironment::new(&definitions);
    let mut ctx = super::LoweringContext::new(&[]);
    ctx.push_scope();
    let outer = ctx.declare_local("x".into(), integer);
    let scrutinee = ctx.declare_local("state".into(), state);
    let span = test_span();
    let expr = |ty, kind| HirExpr { ty, kind, span };
    let var = |ty| expr(ty, HirExprKind::Var("x".into()));
    let declare = |value| expr(types.unit(), HirExprKind::Let {
        name: "x".into(), mutable: false, value: Box::new(value),
    });
    let truth = expr(boolean, HirExprKind::LiteralBool(true));
    let branch = expr(types.unit(), HirExprKind::If {
        cond: Box::new(truth.clone()),
        then_branch: Box::new(declare(var(integer))),
        else_branch: Box::new(declare(var(integer))),
    });
    let loop_expr = expr(types.unit(), HirExprKind::While {
        cond: Box::new(expr(boolean, HirExprKind::Block(HirBlock {
            lines: vec![
                HirLine { expr: declare(truth), drop_result: true },
                HirLine { expr: var(boolean), drop_result: false },
            ],
            ty: boolean, span,
        }))),
        body: Box::new(declare(var(integer))),
    });
    let matched = expr(integer, HirExprKind::Match {
        scrutinee: Box::new(expr(state, HirExprKind::Var("state".into()))),
        arms: ["Left", "Right", "Empty"].into_iter().map(|name| HirMatchArm {
            pattern: HirMatchPattern::Variant(name.into()),
            bind_local: (name != "Empty").then(|| "x".into()),
            bind_ty: (name != "Empty").then_some(integer),
            bind_mode: (name != "Empty").then_some(HirMatchBindMode::Owned),
            body: var(integer),
        }).collect(),
    });
    let mut ops = Vec::new();
    for expression in [branch, loop_expr, matched, var(integer)] {
        super::lower_expr_skeleton(&expression, &mut ops, &mut ctx, &env);
        assert_eq!(ctx.local_place_for_name("x"), Some(&outer));
        assert_eq!(ctx.local_scopes.len(), 2);
    }
    let reads = |ops: &[ResourceOp], expected: &Place| {
        ops.iter().any(|op| matches!(op, ResourceOp::Read { source, .. } if source == expected))
    };
    let shadow = |ops: &[ResourceOp], name: &str| {
        assert!(reads(ops, &outer));
        assert!(ops.iter().any(|op| matches!(op, ResourceOp::DeclareLocal { place, .. }
            if *place == Place::local(name.into(), integer))));
    };
    let branch = ops.iter().find(|op| matches!(op, ResourceOp::Branch { .. })).unwrap();
    let ResourceOp::Branch { then_ops, else_ops, .. } = branch else { unreachable!() };
    shadow(then_ops, "x#0");
    shadow(else_ops, "x#1");
    let loop_op = ops.iter().find(|op| matches!(op, ResourceOp::Loop { .. })).unwrap();
    let ResourceOp::Loop { condition_ops, body_ops, .. } = loop_op else { unreachable!() };
    assert!(reads(condition_ops, &Place::local("x#2".into(), boolean)));
    shadow(body_ops, "x#3");
    let matched = ops.iter().find(|op| matches!(op, ResourceOp::Match { .. })).unwrap();
    let ResourceOp::Match { arms, .. } = matched else { unreachable!() };
    assert_eq!(arms.len(), 3);
    for (arm, name) in arms.iter().zip(["x#4", "x#5"]) {
        let place = Place::local(name.into(), integer);
        assert_eq!(arm.bind_local.as_ref(), Some(&place));
        assert!(reads(&arm.ops, &place));
        assert!(matches!(arm.ops.last(), Some(ResourceOp::EndScope { locals, .. })
            if locals.as_slice() == core::slice::from_ref(&place)));
    }
    assert!(arms[2].bind_local.is_none());
    assert!(reads(&arms[2].ops, &outer));
    assert!(reads(&ops, &outer));
    assert_eq!(ctx.pop_scope(), vec![outer, scrutinee]);
}

#[test]
fn computed_integer_comparisons_refer_to_the_actual_call_arguments() {
    use crate::resource::model::{ResourceConditionFact, ResourceI32RelationOp};
    use alloc::boxed::Box;

    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let boolean = types.bool();
    let module = binary_module(vec![
        wasm_binary(&mut types, "sub", i32_ty, i32_ty, "i32.sub"),
        wasm_binary(&mut types, "ge", i32_ty, boolean, "i32.ge_s"),
        wasm_binary(&mut types, "and", boolean, boolean, "i32.and"),
        wasm_binary(&mut types, "or", boolean, boolean, "i32.or"),
    ]);
    let definitions = super::HirDefinitionIndex::new(&module, &types);
    let env = super::LoweringEnvironment::new(&definitions);
    let expr = |ty, kind| HirExpr {
        ty,
        kind,
        span: test_span(),
    };
    let call = |name: &str, ty, args| {
        expr(
            ty,
            HirExprKind::Call {
                callee: FuncRef::User(name.to_string(), vec![], None),
                args,
            },
        )
    };
    let var = |name: &str| expr(types.i32(), HirExprKind::Var(name.to_string()));
    let diff = call("sub", types.i32(), vec![var("end"), var("start")]);
    let width = call("width", types.i32(), vec![]);
    let guarded = call("ge", types.bool(), vec![diff, width]);
    let sign = call(
        "ge",
        types.bool(),
        vec![var("start"), literal_i32(types.i32(), 0)],
    );
    let other = call("ge", types.bool(), vec![var("other"), literal_i32(types.i32(), 11)]);
    let disjunction = call("or", types.bool(), vec![guarded, other]);
    let cond = call("and", types.bool(), vec![sign, disjunction]);
    let unit = expr(types.unit(), HirExprKind::Unit);
    for kind in [
        HirExprKind::If {
            cond: Box::new(cond.clone()),
            then_branch: Box::new(unit.clone()),
            else_branch: Box::new(unit.clone()),
        },
        HirExprKind::While {
            cond: Box::new(cond),
            body: Box::new(unit),
        },
    ] {
        let mut ctx = super::LoweringContext::new(&[]);
        let mut ops = Vec::new();
        super::lower_expr_skeleton(&expr(types.unit(), kind), &mut ops, &mut ctx, &env);
        let (comparisons, fact) = ops
            .iter()
            .find_map(|op| match op {
                ResourceOp::Branch { condition_fact, .. } => Some((&ops, condition_fact)),
                ResourceOp::Loop {
                    condition_ops,
                    condition_fact,
                    ..
                } => Some((condition_ops, condition_fact)),
                _ => None,
            })
            .unwrap();
        let Some(ResourceConditionFact::All(facts)) = fact else {
            panic!("integer comparison must survive boolean conjunction: {fact:?}");
        };
        assert!(matches!(facts[0], ResourceConditionFact::NonNegative { .. }));
        let ResourceConditionFact::Any(alternatives) = &facts[1] else {
            panic!("both disjuncts must be retained: {facts:?}");
        };
        let args = comparisons
            .iter()
            .filter_map(|op| match op {
                ResourceOp::Call {
                    target: ResourceCallTarget::User { name, .. },
                    args,
                    ..
                } if name == "ge" => Some(args),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(args.len(), 3);
        assert_eq!(alternatives.len(), 2);
        for (alternative, inputs) in alternatives.iter().zip(&args[1..]) {
            assert_eq!(
                *alternative,
                ResourceConditionFact::I32Relation {
                    left: inputs[0].clone(),
                    op: ResourceI32RelationOp::Ge,
                    right: inputs[1].clone(),
                }
            );
        }
    }
}

#[test]
fn ordinary_get_direct_call_is_not_field_projection() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let str_ty = types.str();
    let pair_ty = types.register_named(
        "Pair".to_string(),
        TypeKind::Struct {
            name: "Pair".to_string(),
            type_params: vec![],
            fields: vec![i32_ty, i32_ty],
            field_names: vec!["left".to_string(), "right".to_string()],
        },
    );

    let get_fn = HirFunction {
        doc: None,
        name: "get".to_string(),
        origin_name: "get".to_string(),
        raw_memory_op: None,
        func_ty: function_type(&mut types, vec![pair_ty, str_ty], i32_ty),
        params: vec![
            HirParam {
                name: "pair".to_string(),
                ty: pair_ty,
                mutable: false,
            },
            HirParam {
                name: "field".to_string(),
                ty: str_ty,
                mutable: false,
            },
        ],
        result: i32_ty,
        effect: Effect::Pure,
        body: HirBody::Block(HirBlock {
            lines: vec![HirLine {
                expr: literal_i32(i32_ty, 7),
                drop_result: false,
            }],
            ty: i32_ty,
            span: test_span(),
        }),
        span: test_span(),
    };

    let pair_expr = HirExpr {
        ty: pair_ty,
        kind: HirExprKind::StructConstruct {
            name: "Pair".to_string(),
            type_args: vec![],
            fields: vec![literal_i32(i32_ty, 1), literal_i32(i32_ty, 2)],
        },
        span: test_span(),
    };
    let selector_expr = HirExpr {
        ty: str_ty,
        kind: HirExprKind::LiteralStr(0),
        span: test_span(),
    };
    let call_expr = HirExpr {
        ty: i32_ty,
        kind: HirExprKind::Call {
            callee: FuncRef::User("get".to_string(), vec![], None),
            args: vec![pair_expr, selector_expr],
        },
        span: test_span(),
    };
    let main_fn = HirFunction {
        doc: None,
        name: "main".to_string(),
        origin_name: "main".to_string(),
        raw_memory_op: None,
        func_ty: function_type(&mut types, vec![], i32_ty),
        params: vec![],
        result: i32_ty,
        effect: Effect::Pure,
        body: HirBody::Block(HirBlock {
            lines: vec![HirLine {
                expr: call_expr,
                drop_result: false,
            }],
            ty: i32_ty,
            span: test_span(),
        }),
        span: test_span(),
    };
    let module = HirModule {
        functions: vec![get_fn, main_fn],
        entry: Some("main".to_string()),
        externs: vec![],
        string_literals: vec!["left".to_string()],
        traits: vec![],
        impls: vec![],
    };

    let resource = lower_hir_module(&module, &types);
    let main = resource
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main function should be lowered");
    let ops = &main.blocks[0].ops;

    assert!(
        ops.iter().any(|op| matches!(
            op,
            ResourceOp::Call {
                target: ResourceCallTarget::User { name, .. },
                ..
            } if name == "get"
        )),
        "ordinary direct call named get must remain a call, not a synthetic field read"
    );
    assert!(
        !ops.iter().any(|op| matches!(
            op,
            ResourceOp::Read { source, .. }
                if source.projections.iter().any(|projection| matches!(
                    projection,
                    PlaceProjection::Field { .. } | PlaceProjection::TupleField { .. }
                ))
        )),
        "ordinary direct call named get must not create a field projection read"
    );
}

#[test]
fn transparent_raw_address_return_ignores_ordinary_get_call() {
    let mut types = TypeCtx::new();
    let i32_ty = types.i32();
    let str_ty = types.str();
    let raw_ptr_ty = types.register_named(
        "MemPtr".to_string(),
        TypeKind::Struct {
            name: "MemPtr".to_string(),
            type_params: vec![],
            fields: vec![i32_ty],
            field_names: vec!["raw".to_string()],
        },
    );
    types.mark_compiler_memory_type(raw_ptr_ty, CompilerMemoryType::RawPointer);

    let get_fn = HirFunction {
        doc: None,
        name: "get".to_string(),
        origin_name: "get".to_string(),
        raw_memory_op: None,
        func_ty: function_type(&mut types, vec![raw_ptr_ty, str_ty], i32_ty),
        params: vec![
            HirParam {
                name: "ptr".to_string(),
                ty: raw_ptr_ty,
                mutable: false,
            },
            HirParam {
                name: "field".to_string(),
                ty: str_ty,
                mutable: false,
            },
        ],
        result: i32_ty,
        effect: Effect::Pure,
        body: HirBody::Block(HirBlock {
            lines: vec![HirLine {
                expr: literal_i32(i32_ty, 99),
                drop_result: false,
            }],
            ty: i32_ty,
            span: test_span(),
        }),
        span: test_span(),
    };

    let project_raw_fn = HirFunction {
        doc: None,
        name: "project_raw".to_string(),
        origin_name: "project_raw".to_string(),
        raw_memory_op: None,
        func_ty: function_type(&mut types, vec![raw_ptr_ty], i32_ty),
        params: vec![HirParam {
            name: "ptr".to_string(),
            ty: raw_ptr_ty,
            mutable: false,
        }],
        result: i32_ty,
        effect: Effect::Pure,
        body: HirBody::Block(HirBlock {
            lines: vec![HirLine {
                expr: HirExpr {
                    ty: i32_ty,
                    kind: HirExprKind::Call {
                        callee: FuncRef::User("get".to_string(), vec![], None),
                        args: vec![
                            HirExpr {
                                ty: raw_ptr_ty,
                                kind: HirExprKind::Var("ptr".to_string()),
                                span: test_span(),
                            },
                            literal_str(str_ty, 0),
                        ],
                    },
                    span: test_span(),
                },
                drop_result: false,
            }],
            ty: i32_ty,
            span: test_span(),
        }),
        span: test_span(),
    };

    let main_fn = HirFunction {
        doc: None,
        name: "main".to_string(),
        origin_name: "main".to_string(),
        raw_memory_op: None,
        func_ty: function_type(&mut types, vec![raw_ptr_ty], i32_ty),
        params: vec![HirParam {
            name: "ptr".to_string(),
            ty: raw_ptr_ty,
            mutable: false,
        }],
        result: i32_ty,
        effect: Effect::Pure,
        body: HirBody::Block(HirBlock {
            lines: vec![HirLine {
                expr: HirExpr {
                    ty: i32_ty,
                    kind: HirExprKind::Call {
                        callee: FuncRef::User("project_raw".to_string(), vec![], None),
                        args: vec![HirExpr {
                            ty: raw_ptr_ty,
                            kind: HirExprKind::Var("ptr".to_string()),
                            span: test_span(),
                        }],
                    },
                    span: test_span(),
                },
                drop_result: false,
            }],
            ty: i32_ty,
            span: test_span(),
        }),
        span: test_span(),
    };
    let module = HirModule {
        functions: vec![get_fn, project_raw_fn, main_fn],
        entry: Some("main".to_string()),
        externs: vec![],
        string_literals: vec!["raw".to_string()],
        traits: vec![],
        impls: vec![],
    };

    let resource = lower_hir_module(&module, &types);
    let main = resource
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main function should be lowered");
    let ops = &main.blocks[0].ops;

    assert!(
        ops.iter().any(|op| matches!(
            op,
            ResourceOp::Call {
                target: ResourceCallTarget::User { name, .. },
                ..
            } if name == "project_raw"
        )),
        "transparent return analysis must keep the ordinary wrapper call visible"
    );
    assert!(
        !ops.iter().any(|op| matches!(
            op,
            ResourceOp::RawAddressAlias { .. } | ResourceOp::RawAddressView { .. }
        )),
        "ordinary get in a helper return must not create raw-address projection proof"
    );
}

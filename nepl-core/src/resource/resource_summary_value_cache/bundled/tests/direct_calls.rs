use super::*;

const CHAIN: &str = r#"fn base %fn i32 i32 \x: x
fn forward %fn i32 i32 \x: base x
pub fn sample %fn void i32 \void: forward 19
"#;

fn chain_source(path: &str) -> Option<&'static str> {
    (path == PATH).then_some(CHAIN)
}

#[test]
fn repeated_direct_calls_reuse_checked_instructions_on_a_cold_compile() {
    let library = load(DISTRIBUTION, CHAIN);
    let bytes = ResourceSummaryValueCache::build_bundled_initialized_checks(
        &library.module, &library.source_map, 7,
    ).unwrap().unwrap();
    let bundle = Bundle::decode(&bytes).unwrap();
    assert_eq!(bundle.files[PATH].records.len(), 3);
    let mut cache = ResourceSummaryValueCache::new();
    cache.disable_stable_entry_collection();
    let plain = compile(&mut cache, CHAIN, 7);
    let count = cache.stats().resource_initialized_function_checks;
    cache.clear();
    cache.install_bundled_initialized_checks(Box::leak(bytes.into_boxed_slice()), chain_source);
    assert_eq!(compile(&mut cache, CHAIN, 7), plain);
    assert_eq!(cache.stats().resource_initialized_bundled_functions, 3);
    assert_eq!(cache.stats().resource_initialized_function_checks + 3, count);
    assert!(cache.stats().resource_initialized_bundled_ops > 0);
    cache.clear();
    let changed = CHAIN.replace("base x", "23");
    assert_ne!(compile(&mut cache, &changed, 7), plain);
    assert_eq!(cache.stats().resource_initialized_bundled_functions, 0);
}

#[test]
fn a_single_specialization_cannot_supply_its_caller_with_a_checked_declaration() {
    let library = load(DISTRIBUTION, r#"fn identity <.T> %fn .T .T \x: x
pub fn sample %fn void i32 \void: identity 19
"#);
    let bytes = ResourceSummaryValueCache::build_bundled_initialized_checks(
        &library.module, &library.source_map, 7,
    ).unwrap();
    assert!(bytes.is_none());
}

fn call(types: &TypeCtx, start: u32, name: &str, target: &str) -> ResourceFunction {
    let mut function = literal(types);
    let value = Place::temporary(ResourceId(0), types.i32());
    let span = Span::new(FileId(0), start, start + 1);
    function.name = name.into();
    function.origin_name = name.into();
    function.span = span;
    let effect = EffectOp::UserCall { name: target.into(), effect: Effect::Pure };
    let block = &mut function.blocks[0];
    block.span = span;
    block.terminator = ResourceTerminator::Return { value: Some(value.clone()), span };
    block.ops = vec![
        ResourceOp::CallEffect { effect: effect.clone(), span },
        ResourceOp::Call {
            output: value.clone(),
            target: ResourceCallTarget::User {
                name: target.into(), type_args: Vec::new(), scalar: None, non_owning_address_view: false,
            },
            args: Vec::new(), effect, span,
        },
        ResourceOp::Expr { kind: ResourceExprKind::Call, output: value, ty: types.i32(), span },
    ];
    function
}

#[test]
fn incomplete_or_changed_dependencies_invalidate_all_callers() {
    let types = TypeCtx::new();
    let mut sources = SourceMap::new();
    sources.add(PATH, CHAIN.into());
    let context = ResourceSummaryValueCacheContext::from_source_map(7, &sources).unwrap();
    let module = ResourceModule {
        functions: vec![
            call(&types, 12, "top", "forward"),
            call(&types, 10, "forward", "sample"),
            literal(&types),
        ],
        entry: None,
        string_literals: Vec::new(),
    };
    let collect = |m: &ResourceModule| dependencies::checked(
        &context, &sources, m, &types, |_, _| Some(()), |(), body| Some(body),
    );
    let records = collect(&module);
    assert!(records.iter().all(Option::is_some));
    let matches = |m: &ResourceModule| dependencies::checked(
        &context, &sources, m, &types,
        |index, _| records.get(index)?.as_ref(),
        |record, body| (&body == record).then_some(()),
    );
    assert_eq!(matches(&module), [Some(()); 3]);
    let mut changed = module.clone();
    let ResourceOp::Expr { kind, .. } = &mut changed.functions[2].blocks[0].ops[0] else { panic!() };
    *kind = ResourceExprKind::LiteralI32(20);
    assert_eq!(matches(&changed), [None; 3]);

    // 変更前と同じシンボルを持つ別の宣言にも、両方の検査記録が存在する場合を扱う。
    changed = module.clone();
    changed.functions[2].span.start += 1;
    let alternative = collect(&changed);
    assert!(alternative.iter().all(Option::is_some));
    assert_ne!(alternative[1], records[1]);
    let mixed = dependencies::checked(
        &context, &sources, &changed, &types,
        |index, _| if index == 2 { alternative[2].as_ref() } else { records[index].as_ref() },
        |record, body| (&body == record).then_some(()),
    );
    assert_eq!(mixed, [None, None, Some(())]);

    changed = module.clone();
    changed.functions[2].effect = Effect::Impure;
    assert!(collect(&changed)[0].is_none());
    changed.functions[2] = call(&types, 14, "sample", "forward");
    assert!(collect(&changed).iter().all(Option::is_none));
    changed.functions.pop();
    assert!(collect(&changed).iter().all(Option::is_none));
    changed.functions.push(literal(&types));
    changed.functions.push(call(&types, 16, "sample", "top"));
    assert!(collect(&changed)[0].is_none());
}

#[test]
fn changed_types_and_address_views_are_outside_the_direct_call_subset() {
    let types = TypeCtx::new();
    let mut sources = SourceMap::new();
    sources.add(PATH, CHAIN.into());
    let context = ResourceSummaryValueCacheContext::from_source_map(7, &sources).unwrap();
    let mut module = ResourceModule {
        functions: vec![call(&types, 10, "caller", "sample"), literal(&types)],
        entry: None,
        string_literals: Vec::new(),
    };
    let eligible = |m: &ResourceModule| dependencies::checked(
        &context, &sources, m, &types, |_, _| Some(()), |(), _| Some(()),
    )[0].is_some();
    assert!(eligible(&module));
    module.functions[1].result = types.bool();
    assert!(!eligible(&module));
    module.functions[1] = literal(&types);
    let ResourceOp::Call {
        target: ResourceCallTarget::User { non_owning_address_view, .. }, ..
    } = &mut module.functions[0].blocks[0].ops[1] else { panic!() };
    *non_owning_address_view = true;
    assert!(!eligible(&module));
    module.functions[0] = call(&types, 10, "caller", "sample");
    let ResourceOp::Call {
        target: ResourceCallTarget::User { type_args, .. }, ..
    } = &mut module.functions[0].blocks[0].ops[1] else { panic!() };
    type_args.push(types.i32());
    assert!(!eligible(&module));
}

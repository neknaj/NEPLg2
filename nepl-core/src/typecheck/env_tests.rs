use super::*;
use crate::span::FileId;

fn function(name: &str, ty: TypeId, file: u32, start: u32) -> Binding {
    Binding {
        name: String::from(name),
        ty,
        visibility: Visibility::Pub,
        mutable: false,
        no_shadow: false,
        defined: true,
        span: Span::new(FileId(file), start, start + 1),
        kind: BindingKind::Func {
            constructor: None,
            def_id: None,
            symbol: String::from(name),
            effect: Effect::Pure,
            arity: 1,
            builtin: None,
            field_accessor: None,
            type_param_bounds: BoundEnv::new(),
            inherited_type_args: Vec::new(),
        },
    }
}

fn positions(env: &Env, name: &str) -> Vec<u32> {
    env.lookup_all_callables(name)
        .iter()
        .map(|b| b.span.start)
        .collect()
}

#[test]
fn replacing_a_declaration_keeps_other_files_and_signatures_in_order() {
    let mut types = TypeCtx::new();
    let a = types.function(vec![], vec![types.i32()], types.i32(), Effect::Pure);
    let b = types.function(vec![], vec![types.unit()], types.i32(), Effect::Pure);
    let mut env = Env::new();
    env.insert_global(function("get", a, 1, 10));
    env.insert_global(function("len", a, 1, 20));
    env.insert_global(function("get", b, 1, 30));
    env.insert_global(function("get", a, 2, 40));
    let replacement = function("get", a, 1, 50);
    env.remove_duplicate_func_in_file("get", a, &BoundEnv::new(), replacement.span, &types);
    assert!(env.qualify_same_signature_func_symbols("get", a, &types));
    env.insert_global(replacement);
    assert_eq!(positions(&env, "get"), [30, 40, 50]);
    assert_eq!(positions(&env, "len"), [20]);
    assert!(positions(&env, "missing").is_empty());
    assert_eq!(env.lookup_declared_item("get").unwrap().span.start, 50);
    assert_eq!(env.lookup_all_callables_by_symbol("get").len(), 2);

    let names = [String::from("get"), String::from("len")];
    let shadowed: Vec<_> = env.scopes[0]
        .shadow_candidates(&names)
        .map(|binding| binding.span.start)
        .collect();
    assert_eq!(shadowed, [50, 40, 30, 20]);
}

#[test]
fn callable_lookup_respects_local_scopes_and_ignores_placeholders() {
    let mut types = TypeCtx::new();
    let ty = types.function(vec![], vec![types.i32()], types.i32(), Effect::Pure);
    let mut env = Env::new();
    env.insert_global(function("f", ty, 1, 10));
    env.push_scope();
    let mut placeholder = function("f", ty, 1, 20);
    placeholder.defined = false;
    env.insert_local(placeholder).unwrap();
    assert_eq!(positions(&env, "f"), [10]);
    assert_eq!(env.lookup_declared_item("f").unwrap().span.start, 10);
    env.insert_local(function("f", ty, 1, 30)).unwrap();
    assert_eq!(positions(&env, "f"), [30, 10]);
    let current = env.lookup_all_any_defined("f");
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].span.start, 30);
    env.pop_scope();
    assert_eq!(positions(&env, "f"), [10]);
}

#[test]
fn variant_aliases_do_not_hide_declared_items_or_lose_their_owner() {
    let mut types = TypeCtx::new();
    let ty = types.function(vec![], vec![types.i32()], types.i32(), Effect::Pure);
    let span = Span::new(FileId(1), 20, 21);
    for function_first in [true, false] {
        let mut env = Env::new();
        if function_first {
            env.insert_global(function("Item", ty, 1, 10));
        }
        for binding in Binding::enum_constructors(
            "Boxed",
            "Item",
            ty,
            1,
            Visibility::Pub,
            span,
            DefId::from_span(span),
        ) {
            env.insert_global(binding);
        }
        if !function_first {
            assert!(env.lookup_declared_item("Item").is_none());
            assert!(!env.qualify_same_signature_func_symbols("Item", ty, &types));
            env.insert_global(function("Item", ty, 1, 10));
        }
        assert_eq!(env.lookup_declared_item("Item").unwrap().span.start, 10);
        assert_eq!(env.lookup_all_callables("Item").len(), 2);
        assert_eq!(env.lookup_all_callables_by_symbol("Boxed::Item").len(), 1);
        assert!(env.qualify_same_signature_func_symbols("Item", ty, &types));
        for name in ["Boxed::Item", "Item"] {
            let bindings = env.lookup_all_callables(name);
            let constructor = bindings.iter().find(|b| b.kind.is_enum_variant()).unwrap();
            assert!(matches!(
                &constructor.kind,
                BindingKind::Func { symbol, .. } if symbol == "Boxed::Item"
            ));
        }
    }
}

#[test]
fn a_referenced_definition_is_reachable_only_through_surviving_aliases() {
    let mut types = TypeCtx::new();
    let ty = types.function(vec![], vec![types.i32()], types.i32(), Effect::Pure);
    let mut env = Env::new();
    let original = function("step", ty, 1, 10);
    let declaration = original.span;
    env.insert_global(original);
    for name in ["first", "second"] {
        let mut alias = function(name, ty, 1, if name == "first" { 20 } else { 30 });
        let BindingKind::Func { def_id, symbol, .. } = &mut alias.kind else { unreachable!() };
        *def_id = DefId::from_span(declaration);
        *symbol = String::from("step");
        env.insert_global(alias);
    }
    let replacement = Span::new(FileId(1), 40, 41);
    for (name, available) in [("step", true), ("second", true), ("first", false)] {
        env.remove_duplicate_func_in_file(name, ty, &BoundEnv::new(), replacement, &types);
        assert!(env.lookup_all_callables("step").is_empty());
        assert_eq!(
            env.lookup_callable_defined_at("step", declaration).is_some(),
            available
        );
    }
}

#[test]
fn a_snapshot_shares_global_bindings_until_the_next_mutation() {
    let mut types = TypeCtx::new();
    let ty = types.function(vec![], vec![types.i32()], types.i32(), Effect::Pure);
    let mut env = Env::new();
    env.insert_global(function("pick", ty, 1, 10));
    let snapshot = env.clone();
    let bindings = |env: &Env| env.scopes[0].callables().as_ptr();
    assert_eq!(bindings(&env), bindings(&snapshot));
    env.push_scope();
    env.insert_local(function("pick", ty, 2, 20)).unwrap();
    assert_eq!(positions(&env, "pick"), [20, 10]);
    assert_eq!(positions(&snapshot, "pick"), [10]);
    env.pop_scope();
    assert_eq!(bindings(&env), bindings(&snapshot));
    assert_eq!(env, snapshot);
    env.remove_duplicate_func_in_file("pick", ty, &BoundEnv::new(), Span::new(FileId(1), 40, 41), &types);
    env.insert_global(function("pick", ty, 1, 40));
    assert_ne!(bindings(&env), bindings(&snapshot));
    assert_eq!(positions(&env, "pick"), [40]);
    assert_eq!(positions(&snapshot, "pick"), [10]);
    assert_ne!(env, snapshot);
}

#[test]
fn a_local_callable_only_hides_an_outer_value_when_defined() {
    let ty = TypeCtx::new().i32();
    let mut env = Env::new();
    let mut value = function("item", ty, 1, 10);
    value.kind = BindingKind::Var(None);
    env.insert_local(value).unwrap();
    env.push_scope();
    let mut placeholder = function("item", ty, 1, 20);
    placeholder.defined = false;
    env.insert_local(placeholder).unwrap();
    assert_eq!(env.lookup_value("item").unwrap().span.start, 10);
    env.insert_local(function("item", ty, 1, 30)).unwrap();
    assert!(env.lookup_value("item").is_none());
    env.pop_scope();
    assert_eq!(env.lookup_value("item").unwrap().span.start, 10);
}

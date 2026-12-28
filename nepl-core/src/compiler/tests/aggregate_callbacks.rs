use super::*;

fn reachable(source: &str) -> ReachableFunctionSet {
    let checked = typecheck::typecheck(
        &parse_test_module(source),
        CompileTarget::Wasm,
        BuildProfile::Debug,
        None,
    );
    let module = checked
        .module
        .unwrap_or_else(|| panic!("typecheck: {:?}", checked.diagnostics));
    let named = |name: &str| {
        module
            .functions
            .iter()
            .find(|f| f.origin_name == name)
            .unwrap()
            .name
            .clone()
    };
    let unused = named("unused");
    let mut paths = collect_reachable_function_set(
        &module,
        &[named("main")],
        &checked.types,
        CompileTarget::Wasm,
    );
    assert_eq!(paths.names.contains(&unused), paths.is_conservative_all);
    paths.names = module
        .functions
        .iter()
        .filter(|func| paths.names.contains(&func.name))
        .map(|func| func.origin_name.clone())
        .collect();
    paths
}

const PROGRAM: &str = r#"
#entry main
#target core
#no_prelude

struct Evaluator:
    marker %i32
    check %fn i32 i32

fn get_ref <.T,.I,.R> %fn &.T fn .I &.R \obj\idx:
    #intrinsic "get_field_ref" obj idx

fn apply %fn &Evaluator fn i32 i32 \evaluator\value:
    let run *get_ref evaluator "check"
    run value

fn forward %fn &Evaluator fn i32 i32 \evaluator\value:
    apply evaluator value

fn first %fn i32 i32 \value:
    value

fn second %fn i32 i32 \value:
    2

fn unused %fn i32 i32 \value:
    3

fn main %fn void i32 \void:
    let a Evaluator 7 @first
    let b Evaluator 8 @second
    forward &b forward &a 1
"#;

#[test]
fn resource_reachability_follows_shared_callback_fields_in_both_contexts() {
    let paths = reachable(PROGRAM);
    assert!(!paths.is_conservative_all);
    for name in ["main", "first", "second", "forward", "apply"] {
        assert!(paths.names.contains(name), "{name}: {:?}", paths.names);
    }
    assert!(!paths.names.contains("unused"));
}

#[test]
fn resource_reachability_forgets_mutable_callback_fields() {
    let source = PROGRAM.replace("let a Evaluator", "let mut a Evaluator");
    let paths = reachable(&source);
    assert!(paths.is_conservative_all);
    assert!(paths.names.contains("unused"));
}

#[test]
fn resource_reachability_keeps_unknown_field_selection_conservative() {
    let source = PROGRAM.replace(
        "let a Evaluator 7 @first",
        "let a if true Evaluator 7 @first Evaluator 8 @second",
    );
    let paths = reachable(&source);
    assert!(paths.is_conservative_all);
    assert!(paths.names.contains("unused"));
}

const INDIRECT_PROGRAM: &str = r#"
#entry main
#target core
#no_prelude

struct Evaluator:
    check %fn i32 i32

fn get_ref <.T,.I,.R> %fn &.T fn .I &.R \obj\idx:
    #intrinsic "get_field_ref" obj idx

fn apply %fn &Evaluator i32 \evaluator:
    let run *get_ref evaluator "check"
    run 1

fn forward %fn &Evaluator fn fn &Evaluator i32 i32 \evaluator\check:
    check evaluator

fn first %fn i32 i32 \value:
    value

fn unused %fn i32 i32 \value:
    3

fn main %fn void i32 \void:
    let a Evaluator @first
    forward &a @apply
"#;

#[test]
fn resource_reachability_uses_real_arguments_for_callbacks_invoked_inside_the_callee() {
    let paths = reachable(INDIRECT_PROGRAM);
    assert!(!paths.is_conservative_all);
    for name in ["main", "first", "forward", "apply"] {
        assert!(paths.names.contains(name), "{name}: {:?}", paths.names);
    }
    assert!(!paths.names.contains("unused"));
}

#[test]
fn resource_reachability_preserves_unused_and_escaping_callback_bodies() {
    for body in [
        "1",
        "let saved %fn &Evaluator i32 check\n    check evaluator",
    ] {
        let paths =
            reachable(&INDIRECT_PROGRAM.replace("    check evaluator", &format!("    {body}")));
        assert!(paths.is_conservative_all, "{body}");
        assert!(paths.names.contains("apply"));
        assert!(paths.names.contains("unused"));
    }
}

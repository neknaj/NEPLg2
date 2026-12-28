use super::*;

#[path = "function_boundaries/aliases.rs"]
mod aliases;

const STEP: &str = r"fn step %fn i32 i32 \x: x";
const ZERO: &str = r"fn zero %fn i32 i32 \_: 0";
const CHOOSE: &str = r"fn choose %fn bool fn i32 i32 \flag: if flag @step @zero";
const BINARY: &str = r"fn binary %fn bool fn i32 i32 \flag\x: if flag x 0";
const APPLY: &str = r"fn apply %fn fn i32 i32 fn i32 i32 \f\x: f x";
const FACTORY: &str = r"fn factory %fn fn bool fn i32 i32 i32 \g: apply g true 42";
const INVOKE: &str = r"fn invoke %fn fn bool fn i32 i32 fn i32 i32 \g\x: g true x";

fn programs(extra: &str, body: &str) -> [String; 2] {
    let entry = format!("fn main %fn void i32 \\void:\n    {body}");
    let mut items = [STEP, ZERO, CHOOSE, BINARY, APPLY, FACTORY, INVOKE, extra, &entry];
    let header = "#entry main\n#target core\n#no_prelude\n";
    let normal = format!("{header}{}\n", items.join("\n"));
    items.reverse();
    [normal, format!("{header}{}\n", items.join("\n"))]
}

#[test]
fn a_callback_may_return_the_function_expected_by_its_consumer() {
    for body in [
        "factory @choose",
        "factory choose",
        "factory %fn bool fn i32 i32 @choose",
        "let f %fn bool fn i32 i32 @choose\n    factory @f",
        "@choose |> factory",
    ] {
        for source in programs("", body) {
            assert_eq!(run_main_i32(&source), 42, "{source}");
        }
    }
}

#[test]
fn an_immediate_application_uses_the_passed_functions_own_arity() {
    for body in ["invoke @choose 42", "invoke @binary 42"] {
        for source in programs("", body) {
            assert_eq!(run_main_i32(&source), 42, "{source}");
        }
    }
}

#[test]
fn a_callback_can_be_forwarded_before_its_application() {
    let forward = r"fn forward %fn i32 fn fn bool fn i32 i32 i32 \x\g: invoke @g x";
    for body in ["forward 42 @choose", "forward 42 @binary"] {
        for source in programs(forward, body) {
            assert_eq!(run_main_i32(&source), 42, "{source}");
        }
    }
}

#[test]
fn passing_a_binary_function_cannot_create_a_partial_application() {
    for source in programs("", "factory @binary") {
        let errors = diagnostics_for_src_with_target(&source, CompileTarget::Wasm)
            .into_iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
        assert_eq!(
            errors[0].code,
            DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch),
            "{source}\n{errors:?}"
        );
        assert!(
            errors[0].message.contains("takes 1 argument and returns `fn i32 i32`"),
            "{source}\n{errors:?}"
        );
        assert!(
            errors[0].notes.iter().any(|note| note.contains("takes 2 arguments and returns `i32`")),
            "{source}\n{errors:?}"
        );
        let span = errors[0].primary.span;
        assert_eq!(span.start as usize, source.find("@binary").unwrap() + 1);
        assert_eq!(&source[span.start as usize..span.end as usize], "binary");
    }
}

#[test]
fn a_returned_function_can_itself_return_another_function() {
    let declarations = r"fn select %fn bool fn bool fn i32 i32 \_: @choose
fn eval %fn fn bool fn bool fn i32 i32 i32 \g: g true true 42";
    for body in ["eval @select", "eval %fn bool fn bool fn i32 i32 @select"] {
        for source in programs(declarations, body) {
            assert_eq!(run_main_i32(&source), 42, "{source}");
        }
    }
}

#[test]
fn an_annotation_can_constrain_a_callback_result_before_its_argument() {
    let declaration = r"fn evaluate %fn fn bool fn i32 i32 i32 \g: apply %fn i32 i32 g false 42";
    for source in programs(declaration, "evaluate %fn bool fn i32 i32 @choose") {
        assert_eq!(run_main_i32(&source), 0, "{source}");
    }
}

#[test]
fn incompatible_uses_of_one_callback_do_not_depend_on_call_order() {
    for body in [
        "let _ invoke @binary 42\n    invoke @choose 42",
        "let _ invoke @choose 42\n    invoke @binary 42",
    ] {
        for source in programs("", body) {
            let errors = diagnostics_for_src_with_target(&source, CompileTarget::Wasm)
                .into_iter()
                .filter(|diagnostic| diagnostic.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
            assert_eq!(errors[0].code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch));
            assert_eq!(errors[0].primary.span.start as usize, source.find("@binary").unwrap() + 1);
        }
    }
}

#[test]
fn an_inactive_argument_does_not_change_the_active_indirect_call() {
    let body = "#if[target=llvm]\n    let _ invoke @choose 42\n    invoke @binary 42";
    for source in programs("", body) {
        assert_eq!(run_main_i32(&source), 42, "{source}");
    }
}

const OVERLOAD: &str = r"fn flag_number %fn bool i32 \flag: if flag 11 22
fn choose %fn bool fn bool i32 \_: @flag_number";

#[test]
fn a_shared_return_boundary_does_not_select_an_overload_by_order() {
    for source in programs(OVERLOAD, "invoke @choose 42") {
        assert_eq!(run_main_i32(&source), 42, "{source}");
    }
}

#[test]
fn an_alias_preserves_the_callback_overloads_and_their_return_types() {
    let declarations = format!("{OVERLOAD}\nfn selected choose;");
    for (body, result) in [
        ("invoke @selected 42", 42),
        ("invoke selected 42", 42),
        ("let f %fn bool fn bool i32 @selected\n    f true false", 22),
    ] {
        for source in programs(&declarations, body) {
            assert_eq!(run_main_i32(&source), result, "{source}");
        }
    }
}

#[test]
fn a_shared_boundary_does_not_disambiguate_an_unconstrained_alias() {
    let declarations = format!("{OVERLOAD}\nfn selected choose;");
    for source in programs(&declarations, "let f @selected\n    invoke @f 42") {
        let errors = diagnostics_for_src_with_target(&source, CompileTarget::Wasm)
            .into_iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
        assert_eq!(errors[0].code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous));
        let span = errors[0].primary.span;
        assert_eq!(&source[span.start as usize..span.end as usize], "selected");
        assert_eq!(span.start as usize, source.find("@selected").unwrap() + 1);
        assert_eq!(errors[0].secondary.len(), 2);
    }
}

fn check_aliases(cases: &[(&str, &str)]) {
    for &(declaration, body) in cases {
        for source in programs(declaration, body) {
            assert_eq!(run_main_i32(&source), 42, "{source}");
        }
    }
}

#[test]
fn function_aliases_preserve_callback_signatures() {
    check_aliases(&[
        ("fn selected choose;", "invoke @selected 42"),
        ("fn selected invoke;", "selected @choose 42"),
    ]);
}

#[test]
fn bare_function_bindings_preserve_callback_signatures() {
    check_aliases(&[
        ("", "let selected choose\n    invoke @selected 42"),
        ("", "let selected invoke\n    selected @choose 42"),
    ]);
}

#[test]
fn explicit_function_bindings_preserve_callback_signatures() {
    check_aliases(&[
        ("", "let selected @choose\n    invoke @selected 42"),
        ("", "let selected @invoke\n    selected @choose 42"),
    ]);
}

#[test]
fn inferred_references_preserve_callback_signatures() {
    check_aliases(&[
        ("", "invoke choose 42"),
        ("", "invoke binary 42"),
        ("fn forward %fn fn bool fn i32 i32 i32 \\g:\n    let callback @g\n    invoke callback 42",
            "forward choose"),
    ]);
}

#[test]
fn aliases_do_not_allow_a_partial_application_or_a_second_calling_convention() {
    for (aliases, body, marked) in [
        ("fn selected binary;", "factory @selected", "selected"),
        ("fn consume factory;", "consume @binary", "binary"),
        ("", "let selected binary\n    factory @selected", "selected"),
        ("", "let selected @binary\n    factory @selected", "selected"),
        (
            "fn selected choose;\nfn direct binary;",
            "let _ invoke @selected 42\n    invoke @direct 42",
            "direct",
        ),
    ] {
        for source in programs(aliases, body) {
            let errors = diagnostics_for_src_with_target(&source, CompileTarget::Wasm)
                .into_iter()
                .filter(|diagnostic| diagnostic.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
            assert_eq!(errors[0].code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch));
            let span = errors[0].primary.span;
            assert_eq!(&source[span.start as usize..span.end as usize], marked);
            assert_eq!(span.start as usize, source.find(&format!("@{marked}")).unwrap() + 1);
        }
    }
}

#[test]
fn a_binding_with_arguments_still_calls_the_selected_function() {
    check_aliases(&[
        ("fn selected choose;", "let value selected true 42\n    value"),
        ("fn selected choose;", "let f selected true\n    f 42"),
        ("fn selected choose;", "let f true |> selected\n    apply f 42"),
        ("fn selected invoke;", "selected @binary 42"),
        ("fn selected choose;\nfn other selected;", "invoke @other 42"),
        ("fn selected choose;", "let selected binary\n    invoke @selected 42"),
    ]);
}

const SELECTOR: &str = r"fn selector %fn i32 fn bool fn i32 i32 \_: @choose";
const DEFAULT_SELECTOR: &str = r"fn default_selector %fn void fn bool fn i32 i32 \void: @choose";

#[test]
fn a_factory_result_keeps_its_boundary_through_a_local_binding() {
    check_aliases(&[
        (SELECTOR, "let selected selector 0\n    invoke @selected 42"),
        (SELECTOR, "let selected 0 |> selector\n    invoke @selected 42"),
        (SELECTOR, "let selected %fn bool fn i32 i32 selector 0\n    invoke selected 42"),
        (SELECTOR, "let selected selector 0\n    let callback @selected\n    invoke callback 42"),
    ]);
}

#[test]
fn a_zero_argument_factory_is_called_before_its_result_is_consumed() {
    check_aliases(&[
        (DEFAULT_SELECTOR, "let selected default_selector\n    invoke @selected 42"),
        (DEFAULT_SELECTOR, "invoke default_selector 42"),
        (DEFAULT_SELECTOR, "default_selector |> invoke 42"),
    ]);
}

#[test]
fn a_factory_result_passed_directly_keeps_its_boundary() {
    check_aliases(&[
        (SELECTOR, "invoke selector 0 42"),
        (SELECTOR, "selector 0 |> invoke 42"),
    ]);
}

#[test]
fn a_callback_parameter_keeps_its_shape_when_bound_without_an_annotation() {
    let forward = r"fn forward %fn fn bool fn i32 i32 i32 \g:
    let callback g
    invoke @callback 42";
    check_aliases(&[(forward, "forward @choose"), (forward, "forward @binary")]);
}

#[test]
fn a_second_binding_preserves_the_same_function_value_as_the_first() {
    check_aliases(&[
        ("", "let f @choose\n    let callback f\n    invoke @callback 42"),
        ("", "let f @binary\n    let callback f\n    invoke @callback 42"),
        ("", "let f @choose\n    let callback %fn bool fn i32 i32 f\n    invoke callback 42"),
        ("", "let take @invoke\n    let pass take\n    pass @choose 42"),
        ("", "let f @choose\n    let callback f true\n    callback 42"),
    ]);
}

#[test]
fn a_zero_argument_local_is_called_unless_a_function_value_is_requested() {
    let thunk = r"fn thunk %fn void i32 \void: 42
fn run %fn fn void i32 i32 \f: f";
    check_aliases(&[
        (thunk, "let f @thunk\n    let n f\n    n"),
        (thunk, "let f @thunk\n    let callback @f\n    run @callback"),
        (thunk, "let f @thunk\n    let callback %fn void i32 f\n    run @callback"),
    ]);
    for source in programs(thunk, "let f @thunk\n    let n f\n    let _ @n\n    42") {
        let errors = diagnostics_for_src_with_target(&source, CompileTarget::Wasm)
            .into_iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
        assert_eq!(
            errors[0].code,
            DiagnosticCode::Type(TypeDiagnosticCode::FunctionRefRequiresCallable)
        );
        assert_eq!(errors[0].primary.span.start as usize, source.find("@n").unwrap() + 1);
    }
}

#[test]
fn a_callback_factory_result_can_be_passed_directly_or_through_a_binding() {
    for expression in [
        "invoke g 0 42",
        "g 0 |> invoke 42",
        "let selected %fn bool fn i32 i32 g 0\n    invoke @selected 42",
        "let selected g 0\n    invoke @selected 42",
        "let selected 0 |> g\n    invoke selected 42",
        "let selected g step 0\n    invoke selected 42",
    ] {
        let declarations = format!(
            "{SELECTOR}\nfn forward %fn fn i32 fn bool fn i32 i32 i32 \\g:\n    {expression}"
        );
        for source in programs(&declarations, "forward @selector") {
            assert_eq!(run_main_i32(&source), 42, "{source}");
        }
    }
}

#[test]
fn storing_an_intermediate_result_does_not_enable_partial_application() {
    let declarations = r"fn direct %fn i32 fn bool fn i32 i32 \_\flag\x: if flag x 0
fn forward %fn fn i32 fn bool fn i32 i32 i32 \g:
    let selected g 0
    invoke @selected 42";
    for source in programs(declarations, "forward @direct") {
        let errors = diagnostics_for_src_with_target(&source, CompileTarget::Wasm)
            .into_iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
        assert_eq!(errors[0].code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch));
        let span = errors[0].primary.span;
        assert_eq!(&source[span.start as usize..span.end as usize], "direct");
        assert_eq!(span.start as usize, source.find("@direct").unwrap() + 1);
    }
}

#[test]
fn nested_operands_count_once_for_the_declared_function() {
    let direct = r"fn direct %fn i32 fn bool fn i32 i32 \_\flag\x: if flag x 0
fn forward %fn fn i32 fn bool fn i32 i32 i32 \g:
    let value g step 0 true 42
    value";
    let returning = r"fn pair %fn i32 fn bool fn bool fn i32 i32 \_\_: @choose
fn forward %fn fn i32 fn bool fn bool fn i32 i32 i32 \g:
    let selected g step 0 true
    invoke @selected 42";
    check_aliases(&[(direct, "forward @direct"), (returning, "forward @pair")]);
}

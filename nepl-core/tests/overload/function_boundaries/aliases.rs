use super::*;
use nepl_core::diagnostic_codes::ResolveDiagnosticCode;

#[test]
fn the_alias_and_the_definition_use_the_same_function_type() {
    check_aliases(&[
        ("", "fn selected step;\n    selected 42"),
        ("", "fn selected @choose;\n    invoke @selected 42"),
        ("", "fn selected choose;\n    invoke selected 42"),
        ("", "fn selected choose;\n    fn next selected;\n    invoke @next 42"),
        ("", "fn next selected;\n    fn selected choose;\n    invoke @next 42"),
        (
            "",
            "fn selected local;\n    fn local %fn bool fn i32 i32 \\b: choose b\n    invoke @selected 42",
        ),
        ("", "fn selected step;\n    fn inner %fn void i32 \\void: selected 42\n    inner"),
    ]);
}

#[test]
fn an_inner_alias_shadows_only_inside_its_scope() {
    check_aliases(&[
        ("fn selected zero;", "fn selected step;\n    selected 42"),
        ("fn selected binary;", "fn selected choose;\n    factory @selected"),
        ("fn selected step;", "fn selected selected;\n    selected 42"),
        (
            "fn selected step;\nfn outer %fn void i32 \\void: selected 42",
            "fn selected zero;\n    outer",
        ),
        (
            "fn selected step;",
            "#if[target=llvm]\n    fn selected zero;\n    selected 42",
        ),
    ]);
}

#[test]
fn a_local_alias_preserves_all_overloads_and_reports_an_unconstrained_reference_once() {
    check_aliases(&[
        (OVERLOAD, "fn selected choose;\n    invoke @selected 42"),
        (OVERLOAD, "fn selected choose;\n    invoke selected 42"),
    ]);
    for source in programs(OVERLOAD, "fn selected choose;\n    let f @selected\n    invoke @f 42") {
        let errors = errors(&source);
        assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
        assert_eq!(errors[0].code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous));
        let span = errors[0].primary.span;
        assert_eq!(span.start as usize, source.find("@selected").unwrap() + 1);
        assert_eq!(&source[span.start as usize..span.end as usize], "selected");
        assert_eq!(errors[0].secondary.len(), 2);
    }
}

fn errors(source: &str) -> Vec<nepl_core::diagnostic::Diagnostic> {
    diagnostics_for_src_with_target(source, CompileTarget::Wasm)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

#[test]
fn unresolved_or_cyclic_aliases_report_the_cause_once_in_each_scope() {
    for (declarations, target) in [
        ("fn selected missing;", "missing"),
        ("fn selected selected;", "selected"),
        ("fn selected other;\nfn other selected;", "other"),
        ("fn other missing;\nfn selected other;", "missing"),
    ] {
        let local = format!("{}\n    selected 42", declarations.replace('\n', "\n    "));
        for (extra, body) in [(declarations, "selected 42"), ("", local.as_str())] {
            for source in programs(extra, body) {
                let errors = errors(&source);
                assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
                assert_eq!(
                    errors[0].code,
                    DiagnosticCode::Resolve(ResolveDiagnosticCode::AliasTargetNotFound)
                );
                let span = errors[0].primary.span;
                let start = span.start as usize;
                let end = span.end as usize;
                assert_eq!(&source[start..end], target, "{source}\n{errors:?}");
                assert_eq!(&source[end..end + 1], ";");
                assert!(!errors[0].helps.is_empty());
            }
        }
    }
}

#[test]
fn an_invalid_alias_does_not_hide_an_independent_error() {
    let body = "fn broken missing;\n    let _ broken 42\n    let _ absent\n    42";
    for source in programs("", body) {
        let errors = errors(&source);
        assert_eq!(errors.len(), 2, "{source}\n{errors:?}");
        for (name, code) in [
            ("missing", ResolveDiagnosticCode::AliasTargetNotFound),
            ("absent", ResolveDiagnosticCode::IdentifierUndefined),
        ] {
            assert!(errors.iter().any(|error| {
                let span = error.primary.span;
                error.code == DiagnosticCode::Resolve(code)
                    && &source[span.start as usize..span.end as usize] == name
            }), "{source}\n{errors:?}");
        }
    }
}

#[test]
fn a_function_parameter_can_be_bound_like_any_other_function_value() {
    let forward = r"fn forward %fn fn bool fn i32 i32 i32 \g:
    fn selected g;
    invoke @selected 42";
    check_aliases(&[
        (forward, "forward @choose"),
        (forward, "forward @binary"),
        ("", "let f @choose\n    fn selected @f;\n    invoke @selected 42"),
        ("", "let f @choose\n    fn selected f;\n    fn copy selected;\n    invoke copy 42"),
    ]);
}

#[test]
fn a_visible_value_precedes_a_named_function_in_an_alias_initializer() {
    let declarations = r"fn use_value %fn fn i32 i32 i32 \step:
    fn selected step;
    selected 42";
    for (extra, body) in [
        (declarations, "use_value @zero"),
        ("", "let step @zero\n    fn selected step;\n    selected 42"),
        ("", "let step @zero\n    fn selected @step;\n    selected 42"),
    ] {
        for source in programs(extra, body) {
            assert_eq!(run_main_i32(&source), 0, "{source}");
        }
    }
}

#[test]
fn binding_a_function_variable_moves_it_once_and_rejects_non_functions() {
    use nepl_core::diagnostic_codes::{ResourceCellDiagnosticCode, ResourceDiagnosticCode};

    for (body, code, marked) in [
        (
            "let f @step\n    fn selected f;\n    let _ @f\n    selected 42",
            DiagnosticCode::Resource(ResourceDiagnosticCode::Cell(ResourceCellDiagnosticCode::Moved)),
            "@f",
        ),
        (
            "let step 7\n    fn selected step;\n    42",
            DiagnosticCode::Type(TypeDiagnosticCode::FunctionRefRequiresCallable),
            "step;",
        ),
    ] {
        for source in programs("", body) {
            let loaded = Loader::new(stdlib_root())
                .load_inline("alias.nepl".into(), source.clone())
                .unwrap();
            let result = nepl_core::compile_module_with_source_map(
                loaded.module,
                Some(&loaded.source_map),
                nepl_core::CompileOptions { target: Some(CompileTarget::Wasm), ..Default::default() },
            );
            let Err(nepl_core::CoreError::Diagnostics(diagnostics)) = result else {
                panic!("expected a rejected alias in {source}");
            };
            let errors = diagnostics.iter().filter(|d| d.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
            assert_eq!(errors[0].code, code, "{source}\n{errors:?}");
            let span = errors[0].primary.span;
            let start = source.find(marked).unwrap() + usize::from(marked.starts_with('@'));
            assert_eq!(span.start as usize, start);
        }
    }
}

#[test]
fn aliases_preserve_captures_and_inherited_type_arguments() {
    let captured = r"fn outer <.T> %fn .T .T \x:
    fn inner <.U> %fn .U .T \_: x
    fn selected inner;
    selected true";
    let generic = r"fn outer <.T> %fn .T .T \x:
    fn inner %fn .T .T \y: y
    fn selected inner;
    let f @selected
    f x";
    for declarations in [captured, generic] {
        check_aliases(&[(declarations, "if outer true outer 42 0")]);
    }
}

#[test]
fn aliases_preserve_effect_and_shadowing_contracts() {
    for (declaration, body, code) in [
        (
            r"fn read %impure fn i32 i32 \x: x",
            "fn selected read;\n    selected 42",
            "effect.pure.calls_impure",
        ),
        (
            "fn noshadow selected step;",
            "fn selected zero;\n    selected 42",
            "resolve.shadow.no_shadow_violation",
        ),
    ] {
        for source in programs(declaration, body) {
            let errors = errors(&source);
            assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
            assert_eq!(errors[0].code.as_str(), code, "{source}\n{errors:?}");
            let span = errors[0].primary.span;
            assert_eq!(&source[span.start as usize..span.end as usize], "selected");
        }
    }
}

#[test]
fn an_unresolved_entry_alias_is_diagnosed_at_its_target_only() {
    for target in ["missing", "main"] {
        let source = format!("#entry main\n#target core\n#no_prelude\nfn main {target};\n");
        let errors = errors(&source);
        assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
        assert_eq!(
            errors[0].code,
            DiagnosticCode::Resolve(ResolveDiagnosticCode::AliasTargetNotFound)
        );
        let span = errors[0].primary.span;
        assert_eq!(span.start as usize, source.rfind(target).unwrap());
    }
}

#[test]
fn a_later_value_binding_does_not_replace_an_earlier_call() {
    for declaration in ["fn selected step;", r"fn selected %fn i32 i32 \x: x"] {
        for body in [
            format!("{declaration}\n    let n selected 42\n    let selected false\n    if selected 0 n"),
            format!("let n selected 42\n    let selected false\n    {declaration}\n    if selected 0 n"),
            format!("{declaration}\n    let selected selected 42\n    selected"),
            format!("let selected selected 42\n    {declaration}\n    selected"),
        ] {
            for source in programs("", &body) {
                assert_eq!(run_main_i32(&source), 42, "{source}");
            }
        }
    }
}

#[test]
fn replacing_a_name_keeps_the_body_referenced_by_an_existing_alias() {
    check_aliases(&[
        ("fn step step;", "step 42"),
        ("fn saved step;\nfn step zero;", "saved 42"),
        ("fn saved step;\nfn step zero;", "let f @saved\n    f 42"),
        (
            "",
            "fn local %fn i32 i32 \\x: x\n    fn saved local;\n    fn local zero;\n    saved 42",
        ),
    ]);
}

#[test]
fn a_forward_value_is_considered_only_after_visible_functions() {
    check_aliases(&[
        ("", "let selected @step\n    let step @zero\n    selected 42"),
        ("", "fn selected step;\n    let step @zero\n    selected 42"),
        ("", "let selected @next\n    let next @step\n    selected 42"),
        ("", "fn selected next;\n    let next @step\n    selected 42"),
    ]);
}

#[test]
fn a_forward_function_value_passes_its_boundary_to_the_consumer() {
    check_aliases(&[
        ("", "let selected @next\n    let next @choose\n    invoke @selected 42"),
        ("", "fn selected next;\n    let next @choose\n    invoke @selected 42"),
        ("", "let n invoke @next 42\n    let next @choose\n    n"),
    ]);
}

#[test]
fn an_enclosing_value_precedes_inner_functions_for_shape_and_type_checking() {
    for (value, inner) in [("choose", "binary"), ("binary", "choose")] {
        for end in [
            "invoke @callback 42",
            "let selected @callback\n        invoke @selected 42",
            "fn selected callback;\n        invoke @selected 42",
        ] {
            let body = format!(
                "let callback @{value}\n    block:\n        fn callback {inner};\n        {end}"
            );
            check_aliases(&[("", &body)]);
        }
    }
}

#[test]
fn a_forward_binding_observes_the_same_application_rule_as_a_direct_one() {
    for value in ["choose", "@choose"] {
        for body in [
            format!("let n invoke @next 42\n    let next {value}\n    n"),
            format!("let selected @next\n    let next {value}\n    invoke @selected 42"),
            format!("fn selected next;\n    let next {value}\n    invoke @selected 42"),
        ] {
            check_aliases(&[("", &body)]);
        }
    }
}

#[test]
fn a_forward_reference_distinguishes_a_nullary_call_from_a_function_value() {
    check_aliases(&[
        (DEFAULT_SELECTOR, "let n invoke @next 42\n    let next default_selector\n    n"),
        (DEFAULT_SELECTOR, "let n invoke next 42\n    let next @default_selector\n    n"),
    ]);
}

#[test]
fn a_forward_reference_uses_the_parameter_in_its_initializer() {
    for value in ["step", "@step"] {
        let declaration = format!(
            "fn call %fn fn bool fn i32 i32 i32 \\step:\n    let n invoke @next 42\n    let next {value}\n    n"
        );
        check_aliases(&[(&declaration, "call @choose")]);
    }
}

#[test]
fn a_shadow_diagnostic_identifies_the_binding_that_remains_visible() {
    for (prefix, expected, detail) in [
        ("", ResolveDiagnosticCode::ShadowOuterDefinition, "takes precedence"),
        ("noshadow ", ResolveDiagnosticCode::ShadowNoShadowViolation, "reserves the name"),
    ] {
        let body = format!(
            "let {prefix}callback @step\n    block:\n        fn callback zero;\n        callback 42"
        );
        for source in programs("", &body) {
            let diagnostics = diagnostics_for_src_with_target(&source, CompileTarget::Wasm);
            let matching: Vec<_> = diagnostics.iter()
                .filter(|d| d.code == DiagnosticCode::Resolve(expected))
                .collect();
            assert_eq!(matching.len(), 1, "{source}\n{diagnostics:?}");
            let diagnostic = matching[0];
            assert!(diagnostic.message.contains(detail), "{source}\n{diagnostics:?}");
            assert_eq!(diagnostic.secondary.len(), 1, "{source}\n{diagnostics:?}");
            assert_eq!(diagnostic.primary.span.start as usize, source.find("callback zero").unwrap());
            assert_eq!(diagnostic.secondary[0].span.start as usize, source.find("callback @step").unwrap());
            if prefix.is_empty() {
                assert_eq!(run_main_i32(&source), 42, "{source}");
            } else {
                assert_eq!(diagnostics.iter().filter(|d| d.severity == Severity::Error).count(), 1);
            }
        }
    }
}

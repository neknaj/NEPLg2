use super::*;

#[test]
fn never_is_required_on_every_returning_path_of_a_never_function() {
    for expression in ["unit", "42", "if true stop 7", "if false 8 stop"] {
        let source = format!(
            r#"#entry main
#target core
#no_prelude
fn stop %fn void never \void:
    #intrinsic "unreachable"
fn main %fn void never \void:
    {expression}
"#
        );
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            let diagnostics = diagnostics_for_src_with_target(&source, target);
            let mismatch = diagnostics
                .iter()
                .find(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::ReturnTypeMismatch))
                .unwrap_or_else(|| panic!("{source}\n{diagnostics:#?}"));
            assert!(mismatch.message.contains("never"));
            assert!(!mismatch.secondary.is_empty());
            assert!(!mismatch.helps.is_empty());
        }
    }
}

#[test]
fn explicit_never_does_not_erase_a_returning_value() {
    let source = r"#entry main
#target core
#no_prelude
fn main %fn void i32 \void:
    %never 7
";
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let diagnostics = diagnostics_for_src_with_target(source, target);
        assert!(
            diagnostics
                .iter()
                .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::AnnotationMismatch)),
            "{diagnostics:#?}",
        );
    }
}

#[test]
fn function_types_preserve_never_even_when_wasm_results_are_empty() {
    use nepl_core::ast::Effect;
    use nepl_core::types::TypeCtx;

    let mut ctx = TypeCtx::new();
    let arg = ctx.str();
    let never = ctx.never();
    let stop = ctx.function(Vec::new(), vec![arg], never, Effect::Pure);
    for result in [ctx.unit(), ctx.i32()] {
        let returning = ctx.function(Vec::new(), vec![arg], result, Effect::Pure);
        assert!(ctx.unify(returning, stop).is_err());
        assert!(ctx.unify(stop, returning).is_err());
        assert_eq!(ctx.unify(never, result), Ok(result));
        assert_eq!(ctx.unify(result, never), Ok(result));
    }
}

const DEFINITIONS: &str = r"fn read %fn i32 bool \_: true
fn read %fn i32 i32 \x: x
fn to_number %fn bool i32 \x: if x 22 33
fn keep <.T> %fn .T .T \x: x
fn first <.T> %fn .T fn i32 .T \x\_: x
fn relay <.T> %fn fn .T .T fn .T .T \f\x: f x
fn choose <.T> %fn .T fn .T .T \x\_: x
fn apply %fn fn i32 i32 fn i32 i32 \f\x: f x
fn apply %fn fn i32 bool fn i32 i32 \f\x: to_number f x
fn accept %fn fn i32 i32 fn i32 i32 \f\x: f x
fn select %fn fn i32 i32 fn i32 i32 \f\x: f x
fn select %fn fn i32 bool fn bool i32 \f\_: to_number f 1
fn call %fn i32 fn fn i32 i32 i32 \x\f: f x
fn call %fn i32 fn fn i32 bool i32 \x\f: to_number f x
fn make %fn i32 fn i32 i32 \_: @read
fn make %fn i32 fn bool i32 \_: @to_number
fn build %fn i32 fn i32 i32 \_: @read
fn build %fn i32 fn i32 bool \_: @read";

fn programs(body: &str) -> [String; 2] {
    let reversed = DEFINITIONS.lines().rev().collect::<Vec<_>>().join("\n");
    [DEFINITIONS, &reversed].map(|definitions| {
        let body = body.replace('\n', "\n    ");
        format!(
            "#entry main\n#target core\n#no_prelude\n{definitions}\nfn main %fn void i32 \\void:\n    {body}\n"
        )
    })
}

fn check(body: &str, expected: i32) {
    for source in programs(body) {
        typecheck_src_with_target(&source, CompileTarget::Llvm);
        assert_eq!(run_main_i32(&source), expected, "{body}");
    }
}

#[test]
fn an_inference_hole_keeps_the_other_constraints_on_the_expression() {
    for (body, expected) in [
        ("%i32 %. read 5", 5),
        ("let x %bool %. read 1\nto_number x", 22),
        ("%i32 to_number %. read 1", 22),
        ("%i32 read %. read 3", 3),
        ("%i32 keep %. read 4", 4),
        ("%i32 first %. read 5 2", 5),
        ("to_number %bool keep %. read 1", 22),
    ] {
        check(body, expected);
    }
}

fn check_call_diagnostics(definitions: &str, body: &str, expected: &[(&str, &str)]) {
    let body = body.replace('\n', "\n    ");
    let source = format!(
        "#entry main\n#target core\n#no_prelude\n{definitions}\nfn to_number %fn bool i32 \\x: if x 22 33\nfn main %fn void i32 \\void:\n    {body}\n"
    );
    let mut sites = expected
        .iter()
        .map(|&(code, marker)| {
            let start = source.rfind(marker).unwrap();
            (start, start + marker.len(), code)
        })
        .collect::<Vec<_>>();
    sites.sort_unstable();
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let mut actual = diagnostics_for_src_with_target(&source, target)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| {
                let span = d.primary.span;
                (span.start as usize, span.end as usize, d.code.as_str())
            })
            .collect::<Vec<_>>();
        actual.sort_unstable();
        assert_eq!(actual, sites, "{source}");
    }
}

#[test]
fn the_selected_effect_preserves_the_ascribed_call_result() {
    let effect = [("effect.pure.calls_impure", "read")];
    for impure_i32 in [true, false] {
        let (integer_fn, boolean_fn) = if impure_i32 {
            ("%impure fn", "%fn")
        } else {
            ("%fn", "%impure fn")
        };
        let integer = format!(r"fn read {integer_fn} i32 i32 \x: x");
        let boolean = format!(r"fn read {boolean_fn} i32 bool \_: true");
        for definitions in [
            format!("{integer}\n{boolean}"),
            format!("{boolean}\n{integer}"),
        ] {
            check_call_diagnostics(
                &definitions,
                "%i32 %. read 5",
                if impure_i32 { &effect } else { &[] },
            );
            check_call_diagnostics(
                &definitions,
                "let x %bool %. read 1\nto_number x",
                if impure_i32 { &[] } else { &effect },
            );
        }
    }
}

#[test]
fn an_effect_error_keeps_the_result_type_and_independent_type_errors() {
    let read = r"fn read %impure fn i32 bool \_: true";
    for (call, marker) in [
        ("let x read 1", "read"),
        ("let f %impure fn i32 bool @read\nlet x f 1", "f"),
    ] {
        check_call_diagnostics(
            read,
            &format!("{call}\nlet y %bool to_number x\nto_number x"),
            &[
                ("effect.pure.calls_impure", marker),
                ("type.annotation.mismatch", "%bool"),
            ],
        );
    }
}

#[test]
fn successive_ascriptions_belong_to_one_following_argument() {
    for arg in ["%i32 %i32 5", "%i32 %. 5", "%. %i32 read 5"] {
        check(&format!("let x choose read 1 {arg}\nx"), 1);
    }
    check("let x choose %. read 1 %bool true\nto_number x", 22);
    check("let x choose %. read 1 5\nx", 1);
}

#[test]
fn ascriptions_on_a_pipe_stage_and_on_the_whole_pipeline_have_distinct_scopes() {
    for body in [
        "5 |> %bool read |> to_number",
        "%i32 5 |> %bool read |> to_number",
        "%i32 5 |> %. read |> %i32 to_number",
        "let x %i32 5 |> %bool %. read |> to_number\nx",
        "%i32 read 5 |> %i32 to_number",
        "%i32 read 5 |> %bool keep |> to_number",
    ] {
        check(body, 22);
    }
}

#[test]
fn intermediate_generic_calls_use_the_next_stage_input_as_their_result() {
    for body in [
        "%i32 keep %. read 5 |> to_number",
        "%i32 first read 5 2 |> to_number",
        "let x first %. read 5 2 |> to_number\nx",
        "%i32 first keep %. read 5 2 |> to_number",
        "%i32 choose read 5 true |> to_number",
        "relay %fn .X .X @keep true |> to_number",
        "relay %fn . . keep true |> to_number",
    ] {
        check(body, 22);
    }
}

#[test]
fn a_lambda_inherits_the_same_result_constraint_as_a_named_function() {
    for body in [
        "call 3 %fn i32 bool \\x:\n    read x",
        "3 |> call %fn i32 bool \\x:\n    read x",
        "let f %fn i32 bool %. \\x:\n    read x\nto_number f 3",
    ] {
        check(body, 22);
    }
}

#[test]
fn callback_ascriptions_select_both_the_argument_and_its_consumer() {
    for function in ["read", "@read"] {
        check(&format!("apply %fn i32 bool {function} 3"), 22);
        check(&format!("apply %fn i32 i32 {function} %i32 3"), 3);
        check(&format!("accept %fn i32 . {function} 3"), 3);
        check(&format!("select %fn i32 . {function} 3"), 3);
        check(&format!("select %fn . . {function} true"), 22);
    }
}

#[test]
fn a_function_result_supplied_as_a_value_leaves_the_next_argument_to_the_consumer() {
    for (body, expected) in [
        ("accept %fn i32 i32 make 0 4", 4),
        ("%i32 accept %fn i32 i32 make %i32 0 4", 4),
        ("let f %fn bool i32 make 0\nf true", 22),
        ("apply %fn i32 . make 0 4", 4),
        ("select %fn i32 . build 0 4", 4),
        ("select %fn . . build 0 true", 22),
        ("select build 0 4", 4),
        ("select build 0 true", 22),
    ] {
        check(body, expected);
    }
}

#[test]
fn a_result_mismatch_does_not_turn_a_known_input_type_into_an_ambiguous_call() {
    for expression in [
        "to_number keep read 5",
        "read 5 |> to_number",
        "5 |> read |> to_number",
        "read 5 |> keep |> to_number",
    ] {
        for source in programs(&format!("let x %bool {expression}\nto_number x")) {
            for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
                let errors = diagnostics_for_src_with_target(&source, target)
                    .into_iter()
                    .filter(|d| d.severity == Severity::Error)
                    .collect::<Vec<_>>();
                assert_eq!(errors.len(), 1, "{source}\n{errors:#?}");
                assert_eq!(
                    errors[0].code,
                    DiagnosticCode::Type(TypeDiagnosticCode::AnnotationMismatch)
                );
                let span = errors[0].primary.span;
                assert_eq!(&source[span.start as usize..span.end as usize], "%bool");
            }
        }
    }
}

#[test]
fn an_unsolved_callback_reports_one_error_at_the_unsolved_reference() {
    for (body, expected) in [
        (
            "apply %fn i32 . @read 3",
            TypeDiagnosticCode::OverloadAmbiguous,
        ),
        (
            "apply %fn i32 . read 3",
            TypeDiagnosticCode::OverloadAmbiguous,
        ),
        (
            "apply %fn bool i32 read 3",
            TypeDiagnosticCode::OverloadNoMatch,
        ),
    ] {
        for source in programs(body) {
            for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
                let errors = diagnostics_for_src_with_target(&source, target)
                    .into_iter()
                    .filter(|d| d.severity == Severity::Error)
                    .collect::<Vec<_>>();
                assert_eq!(errors.len(), 1, "{source}\n{errors:#?}");
                assert_eq!(errors[0].code, DiagnosticCode::Type(expected));
                let span = errors[0].primary.span;
                assert_eq!(&source[span.start as usize..span.end as usize], "read");
            }
        }
    }
}

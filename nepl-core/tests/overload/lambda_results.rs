use super::{diagnostics_for_src_with_target, run_main_i32};
use nepl_core::diagnostic::Severity;
use nepl_core::CompileTarget;

const PROGRAM: &str = r#"#entry main
#target core
#no_prelude
fn observe %impure fn i32 i32 \x: x
fn use %impure fn i32 impure fn impure fn i32 i32 i32 \x\f:
    f x
fn main %impure fn void i32 \void:
    use 42 \x:
        observe x
"#;

#[test]
fn lambda_inherits_the_complete_expected_function_type() {
    for src in [
        PROGRAM.to_owned(),
        PROGRAM.replace("use 42", "42 |> use"),
        PROGRAM.replace("use 42", "let f %impure fn i32 i32") + "    f 42\n",
        PROGRAM.replace(
            "fn observe",
            "fn observe %impure fn i32 bool \\_: false\nfn observe",
        ),
        PROGRAM.replace("observe x", "x"),
    ] {
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            let diags = diagnostics_for_src_with_target(&src, target);
            assert!(
                !diags.iter().any(|d| d.severity == Severity::Error),
                "{src}\n{diags:#?}"
            );
        }
        assert_eq!(run_main_i32(&src), 42, "{src}");
    }
}

#[test]
fn lambda_reports_the_body_error_without_an_internal_function_name() {
    for (src, code, token) in [
        (
            PROGRAM.replace("impure fn impure fn i32 i32", "impure fn fn i32 i32"),
            "effect.pure.calls_impure",
            "observe",
        ),
        (
            PROGRAM.replace("observe x", "true"),
            "type.return.mismatch",
            "true",
        ),
    ] {
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            let diags = diagnostics_for_src_with_target(&src, target);
            let errors = diags
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{src}\n{diags:#?}");
            let d = errors[0];
            assert_eq!(d.code.as_str(), code, "{d:#?}");
            assert!(!d.message.contains("__lambda"), "{d:#?}");
            let span = d.primary.span;
            assert_eq!(&src[span.start as usize..span.end as usize], token);
            if token == "true" {
                let parameters = d.secondary[0].span;
                assert_eq!(
                    &src[parameters.start as usize..parameters.end as usize],
                    "\\x"
                );
            }
        }
    }
}

const PURE: &str = r"fn route %fn i32 fn fn i32 i32 i32 \x\f: f x";
const IMPURE: &str =
    r"fn route %impure fn i32 impure fn impure fn i32 i32 i32 \_\f: f 43";

fn with_callbacks(first: &str, second: &str, entry: &str, body: &str) -> String {
    format!(
        r"#entry main
#target core
#no_prelude
fn observe %impure fn i32 i32 \x: x
fn observe %impure fn i32 bool \_: false
{first}
{second}
fn main %{entry} void i32 \void:
    {body}
"
    )
}

fn check_callback(src: &str, expected: i32) {
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let diagnostics = diagnostics_for_src_with_target(src, target);
        assert!(
            !diagnostics.iter().any(|d| d.severity == Severity::Error),
            "{src}\n{diagnostics:#?}"
        );
    }
    assert_eq!(run_main_i32(src), expected, "{src}");
}

#[test]
fn lambda_effect_overloads_in_both_declaration_orders() {
    for (first, second) in [(PURE, IMPURE), (IMPURE, PURE)] {
        for (entry, body, expected) in [
            ("fn", "42 |> route \\x:\n        x", 42),
            ("impure fn", "route 42 \\x:\n        x", 42),
            ("impure fn", "route 42 \\x:\n        observe x", 43),
            ("impure fn", "42 |> route \\x:\n        observe x", 43),
            ("impure fn", "route 42 %fn i32 i32 \\x:\n        x", 42),
            ("impure fn", "route 42 %impure fn i32 i32 \\x:\n        x", 43),
        ] {
            check_callback(&with_callbacks(first, second, entry, body), expected);
        }
    }
}

#[test]
fn generic_callback_constraints_from_previous_argument_and_result() {
    let pure = r"fn relay <.T,.U> %fn .T fn fn .T .U .U \x\f: f x";
    let impure = r"fn relay <.T,.U> %impure fn .T impure fn impure fn .T .U .U \x\f: f x";
    for (first, second) in [(pure, impure), (impure, pure)] {
        for (entry, result) in [("fn", "x"), ("impure fn", "observe x")] {
            let body = format!("let y %i32 42 |> relay \\x:\n        {result}\n    y");
            check_callback(&with_callbacks(first, second, entry, &body), 42);
        }
    }
}

#[test]
fn callback_effect_diagnostics_at_the_restricted_call() {
    for (first, second) in [(PURE, IMPURE), (IMPURE, PURE)] {
        for (entry, body, token) in [
            ("fn", "route 42 \\x:\n        observe x", "route"),
            ("impure fn", "route 42 %fn i32 i32 \\x:\n        observe x", "observe"),
        ] {
            let src = with_callbacks(first, second, entry, body);
            for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
                let errors = diagnostics_for_src_with_target(&src, target)
                    .into_iter()
                    .filter(|d| d.severity == Severity::Error)
                    .collect::<Vec<_>>();
                assert_eq!(errors.len(), 1, "{src}\n{errors:#?}");
                assert_eq!(errors[0].code.as_str(), "effect.pure.calls_impure");
                let span = errors[0].primary.span;
                assert_eq!(&src[span.start as usize..span.end as usize], token, "{src}");
            }
        }
    }
}

#[test]
fn zero_argument_lambda_values_before_the_first_call() {
    let pure = r"fn take %fn i32 fn fn void i32 i32 \_\f: f";
    let impure = r"fn take %impure fn i32 impure fn impure fn void i32 i32 \_\f: f";
    for (first, second) in [(pure, impure), (impure, pure)] {
        for (entry, body) in [
            ("fn", "42 |> take \\void:\n        42"),
            ("impure fn", "take 42 \\void:\n        observe 42"),
            ("fn", "let step \\void:\n        42\n    take 1 @step"),
        ] {
            check_callback(&with_callbacks(first, second, entry, body), 42);
        }
    }
}

#[test]
fn remaining_callback_ambiguity_in_both_declaration_orders() {
    let boolean = r"fn route %fn i32 fn fn i32 i32 bool \_\_: true";
    for (first, second) in [(boolean, PURE), (PURE, boolean)] {
        let body = "let result route 42 \\x:\n        x\n    0";
        let src = with_callbacks(first, second, "fn", body);
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            let errors = diagnostics_for_src_with_target(&src, target)
                .into_iter()
                .filter(|d| d.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{src}\n{errors:#?}");
            assert_eq!(errors[0].code.as_str(), "type.overload.ambiguous");
            let span = errors[0].primary.span;
            assert_eq!(&src[span.start as usize..span.end as usize], "route");
        }
    }
}

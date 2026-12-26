use super::{diagnostics_for_src_with_target, run_main_i32};
use nepl_core::diagnostic::Severity;
use nepl_core::CompileTarget;

const PROGRAM: &str = r#"#entry main
#target core
#no_prelude
fn observe %impure fn i32 i32 \x: x
fn use %impure fn i32 impure fn (impure fn i32 i32) i32 \x\f:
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
            PROGRAM.replace("(impure fn i32 i32)", "(fn i32 i32)"),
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

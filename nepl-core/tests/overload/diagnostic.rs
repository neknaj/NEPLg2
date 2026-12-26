use super::*;
use nepl_core::diagnostic::Diagnostic;

fn rejected(src: &str, target: CompileTarget) -> Diagnostic {
    let diagnostics = diagnostics_for_src_with_target(src, target);
    let mut errors = diagnostics.iter().filter(|d| d.severity == Severity::Error);
    let error = errors.next().expect("expected an invalid call");
    assert_eq!(
        error.code,
        DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch),
        "{diagnostics:#?}"
    );
    assert!(errors.next().is_none(), "{diagnostics:#?}");
    error.clone()
}

fn source(definitions: &[&str], body: &str) -> String {
    format!(
        "#entry main\n#target core\n#no_prelude\n{}\nfn main %fn void i32 \\void:\n    {body}\n",
        definitions.join("\n"),
    )
}

#[test]
fn match_the_result_then_point_to_the_first_incompatible_argument() {
    let mut defs = [
        r"fn combine %fn bool fn bool bool \x\_: x",
        r"fn combine %fn i32 fn i32 i32 \x\_: x",
    ];
    for _ in 0..2 {
        for (call, span, number, actual, expected) in [
            ("combine flag count", "flag", 1, "bool", "i32"),
            ("flag |> combine count", "flag", 1, "bool", "i32"),
            ("let v combine flag count\n    0", "count", 2, "i32", "bool"),
            (
                "let v flag |> combine count\n    0",
                "count",
                2,
                "i32",
                "bool",
            ),
        ] {
            let src = source(
                &defs,
                &format!("let flag true\n    let count 5\n    {call}"),
            );
            for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
                let error = rejected(&src, target);
                let range = error.primary.span;
                assert_eq!(
                    &src[range.start as usize..range.end as usize],
                    span,
                    "{call}: {error:#?}"
                );
                assert_eq!(
                    error.message,
                    format!(
                        "argument {number} of `combine` has type `{actual}`, expected `{expected}`"
                    )
                );
                assert!(
                    error.helps.iter().any(|s| s.contains("both arguments")),
                    "{error:#?}"
                );
                let labels = error
                    .secondary
                    .iter()
                    .filter_map(|s| s.message.as_deref())
                    .collect::<Vec<_>>();
                assert_eq!(
                    labels.iter().filter(|s| s.starts_with("candidate")).count(),
                    1
                );
                assert!(labels
                    .iter()
                    .any(|s| s.contains(&format!("candidate `combine %fn {expected}"))));
            }
        }
        defs.reverse();
    }
}

#[test]
fn a_later_definition_can_have_the_longest_matching_prefix() {
    let definitions = [
        r"fn pair %fn str fn str i32 \_\_: 1",
        r"fn pair %fn char fn char i32 \_\_: 2",
        r"fn pair %fn f32 fn f32 i32 \_\_: 3",
        r"fn pair %fn i32 fn i32 i32 \_\_: 4",
        r"fn pair %fn bool fn bool i32 \_\_: 5",
    ];
    let src = source(&definitions, "pair true 123");
    let error = rejected(&src, CompileTarget::Wasm);
    assert!(error.message.contains("expected `bool`"), "{error:#?}");
    assert_eq!(error.primary.span.start as usize, src.rfind("123").unwrap());
    assert!(error.secondary.iter().any(|s| s
        .message
        .as_deref()
        .unwrap()
        .contains("candidate `pair %fn bool")));
}

#[test]
fn equally_close_candidates_do_not_suggest_one_arbitrary_type() {
    let mut defs = [
        r"fn select %fn bool fn bool i32 \_\_: 1",
        r"fn select %fn bool fn str i32 \_\_: 2",
    ];
    for _ in 0..2 {
        let src = source(&defs, "select true 23");
        let error = rejected(&src, CompileTarget::Wasm);
        assert!(
            error.message.ends_with("expected `bool` or `str`"),
            "{error:#?}"
        );
        assert!(!error.helps.iter().any(|s| s.contains("both arguments")));
        defs.reverse();
    }
}

#[test]
fn character_that_exceeds_a_byte_has_a_range_diagnostic() {
    let src = source(
        &[
            r"fn read %fn u8 i32 \_: 1",
            r"fn read %fn char bool \_: true",
        ],
        "read 'あ'",
    );
    let error = rejected(&src, CompileTarget::Wasm);
    assert!(error.message.contains("U+3042"), "{error:#?}");
    assert!(error.helps.iter().any(|s| s.contains("U+00FF")));
    let span = error.primary.span;
    assert_eq!(&src[span.start as usize..span.end as usize], "'あ'");
}

#[test]
fn heterogeneous_parameters_do_not_request_two_arguments_of_the_same_type() {
    let src = source(
        &[
            r"fn combine %fn i32 fn bool i32 \x\_: x",
            r"fn combine %fn bool fn i32 bool \x\_: x",
        ],
        "combine false 23",
    );
    let error = rejected(&src, CompileTarget::Wasm);
    assert!(
        !error.helps.iter().any(|s| s.contains("both arguments")),
        "{error:#?}"
    );
    assert!(error.message.contains("argument 1"));
}

#[test]
fn omitted_declarations_do_not_make_one_parameter_type_appear_exhaustive() {
    let src = source(
        &[
            r"fn convert %fn str i32 \_: 0",
            r"fn convert %fn char i32 \_: 1",
            r"fn convert %fn f32 i32 \_: 2",
            r"fn convert %fn i32 i32 \_: 3",
            r"fn convert %fn u8 i32 \_: 4",
        ],
        "convert true",
    );
    let error = rejected(&src, CompileTarget::Wasm);
    assert_eq!(error.secondary.len(), 4, "{error:#?}");
    assert!(error.notes.iter().any(|s| s.contains("showing 4 of 5")));
    assert!(!error.message.contains("expected"));
}

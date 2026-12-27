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
fn incompatible_result_annotation_explains_the_shared_result_type() {
    let mut defs = [
        r"fn choose %fn str fn bool i32 \_\_: 1",
        r"fn choose %fn str fn i32 i32 \_\x: x",
    ];
    for _ in 0..2 {
        let src = source(&defs, "let chosen %str choose \"名🍎\" 1\n    0");
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            let error = rejected(&src, target);
            let label = |s: nepl_core::span::Span| &src[s.start as usize..s.end as usize];
            assert_eq!(label(error.primary.span), "choose");
            assert!(error.message.contains("returns `str`"), "{error:?}");
            assert_eq!(label(error.secondary[0].span), "%str");
            assert_eq!(error.secondary.len(), 3);
            assert!(error.helps.iter().any(|s| s.contains("`%i32`")), "{error:?}");
        }
        defs.reverse();
    }
}

#[test]
fn incompatible_result_does_not_suggest_an_unchecked_overload() {
    let defs = [
        r"fn choose %fn str fn bool bool \_\b: b",
        r"fn choose %fn str fn i32 i32 \_\x: x",
    ];
    let src = source(&defs, "let chosen %str choose \"a\" 1\n    0");
    let error = rejected(&src, CompileTarget::Wasm);
    assert!(error.helps.iter().any(|s| s.contains("`str`")), "{error:?}");
    assert!(!error.helps.iter().any(|s| s.contains("`%bool`") || s.contains("`%i32`")));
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

#[test]
fn a_failed_bound_on_a_matching_signature_outweighs_unrelated_overloads() {
    let mut definitions = [
        r"fn rank <.T: Rank> %fn &.T i32 \_: 1",
        r"fn rank %fn bool i32 \_: 2",
        r"fn rank %fn &Item bool \_: true",
    ];
    for _ in 0..2 {
        let src = source(
            &[
                "trait Rank:\n    fn score %fn Self i32 \\_: 0",
                "struct Item:\n    key %i32",
                definitions[0],
                definitions[1],
                definitions[2],
            ],
            "let value Item 5\n    rank &value",
        );
        let diagnostics = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
        let errors = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{diagnostics:#?}");
        let error = errors[0];
        assert_eq!(
            error.code,
            DiagnosticCode::Type(TypeDiagnosticCode::TraitBoundUnsatisfied),
            "{error:#?}"
        );
        assert!(
            error.message.contains("`Item`") && error.message.contains("`Rank`"),
            "{error:#?}"
        );
        let candidates = error
            .secondary
            .iter()
            .filter_map(|s| s.message.as_deref())
            .filter(|s| s.starts_with("candidate"))
            .collect::<Vec<_>>();
        assert_eq!(candidates.len(), 1);
        assert!(!candidates[0].contains("bool"));
        definitions.reverse();
    }
}

#[test]
fn alternative_bounds_are_attached_to_their_own_definitions() {
    let src = source(
        &[
            "trait Red:\n    fn first %fn Self i32 \\_: 0",
            "trait Blue:\n    fn second %fn Self i32 \\_: 0",
            "struct Shade:\n    key %i32",
            r"fn read <.T: Red> %fn .T i32 \_: 1",
            r"fn read <.T: Blue> %fn .T i32 \_: 2",
            r"fn read %fn str i32 \_: 3",
        ],
        "read (Shade 0)",
    );
    let diagnostics = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
    let error = diagnostics
        .iter()
        .find(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::TraitBoundUnsatisfied))
        .unwrap_or_else(|| panic!("{diagnostics:#?}"));
    for name in ["Red", "Blue"] {
        let expected = format!("`Shade` to implement `{name}`");
        let label = error
            .secondary
            .iter()
            .find(|s| {
                s.message
                    .as_deref()
                    .is_some_and(|msg| msg.contains(&expected))
            })
            .unwrap_or_else(|| panic!("{error:#?}"));
        assert_eq!(
            label.span.start as usize,
            src.find(&format!("read <.T: {name}>")).unwrap()
        );
    }
}

#[test]
fn a_matching_prefix_must_satisfy_its_known_bounds() {
    let mut definitions = [
        r"fn emit <.T: Printable> %fn Sink fn .T i32 \_\_: 1",
        r"fn emit <.T: Printable> %fn .T fn Sink i32 \_\_: 2",
    ];
    for _ in 0..2 {
        for (call, token, number) in [
            (r#"emit input "x""#, "input", 1),
            (r#"input |> emit "x""#, "input", 1),
            (r#"emit "x" input"#, "input", 2),
            (r#""x" |> emit input"#, "input", 2),
        ] {
            let src = source(
                &[
                    r#"trait Printable:
    fn show %fn Self str \_: """#,
                    r#"impl Printable for str:
    fn show %fn str str \s: s"#,
                    "struct Sink:\n    value %i32",
                    "struct Input:\n    value %i32",
                    definitions[0],
                    definitions[1],
                ],
                &format!("let input Input 1\n    {call}"),
            );
            for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
                let error = rejected(&src, target);
                let range = error.primary.span;
                assert_eq!(
                    &src[range.start as usize..range.end as usize],
                    token,
                    "{error:#?}"
                );
                assert_eq!(
                    error.message,
                    format!("argument {number} of `emit` has type `Input`, expected `Sink`")
                );
                assert_eq!(error.secondary.len(), 1);
            }
        }
        definitions.reverse();
    }
}

#[test]
fn trait_method_errors_show_concrete_parameter_types_and_both_locations() {
    for (implementation, code, marker) in [
        (
            "",
            TypeDiagnosticCode::ImplMissingTraitMethod,
            "Mapper",
        ),
        (
            "    fn convert %fn bool fn i32 bool \\flag\\_: flag\n",
            TypeDiagnosticCode::ImplMethodSignatureMismatch,
            "fn bool fn i32 bool",
        ),
        (
            "    fn convert %fn bool fn bool i32 \\_\\_: 1\n",
            TypeDiagnosticCode::ImplMethodSignatureMismatch,
            "fn bool fn bool i32",
        ),
    ] {
        let src = format!(
            r#"#entry main
#target core
#no_prelude

trait Mapper<.T>:
    fn empty %fn Self bool \_: false
    fn convert %fn Self fn .T .T \_\value: value

impl Mapper<i32> for bool:
    fn empty %fn bool bool \_: false
{implementation}
fn main %fn void i32 \void: 0
"#
        );
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            let diagnostics = diagnostics_for_src_with_target(&src, target);
            let errors: Vec<_> = diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect();
            assert_eq!(errors.len(), 1, "{diagnostics:#?}");
            let error = errors[0];
            assert_eq!(error.code, DiagnosticCode::Type(code), "{error:?}");
            assert!(
                error.message.contains("Mapper") && error.message.contains("convert"),
                "{error:?}"
            );
            let marked = &src[error.primary.span.start as usize..error.primary.span.end as usize];
            if code == TypeDiagnosticCode::ImplMissingTraitMethod {
                assert_eq!(marked, "Mapper", "{error:?}");
            } else {
                assert_eq!(marked.trim_start_matches('%'), marker, "{error:?}");
            }
            assert_eq!(error.secondary.len(), 1);
            let required = &error.secondary[0];
            assert_eq!(required.span.start as usize, src.find("convert").unwrap());
            assert!(
                required
                    .message
                    .as_ref()
                    .unwrap()
                    .contains("fn convert %fn bool fn i32 i32"),
                "{error:?}"
            );
            assert!(error.helps[0].contains("%fn bool fn i32 i32"), "{error:?}");
        }
    }
}

#[test]
fn ambiguous_result_suggests_concrete_applications_that_resolve_the_call() {
    let src = r#"#entry main
#target core
#no_prelude
#import "core/result" as *

fn read %fn i32 Result bool i32 \_: Result::Ok true
fn read %fn i32 Result i32 i32 \n: Result::Ok n

fn main %fn void i32 \void:
    match read 1:
        Result::Ok _:
            0
        Result::Err _:
            1
"#;
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let messages = diagnostics_for_src_with_target(src, target);
        let error = messages
            .iter()
            .find(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous))
            .unwrap_or_else(|| panic!("{messages:#?}"));
        assert!(error.helps[0].contains("`%Result bool i32`"), "{error:?}");
        assert!(error.helps[0].contains("`%Result i32 i32`"), "{error:?}");
        for answer in ["bool", "i32"] {
            let fixed = src.replace(
                "match read 1",
                &format!("match %Result {answer} i32 read 1"),
            );
            let messages = diagnostics_for_src_with_target(&fixed, target);
            assert!(
                !messages.iter().any(|d| d.severity == Severity::Error),
                "{messages:#?}"
            );
        }
    }
}

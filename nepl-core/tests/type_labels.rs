mod harness;

#[test]
fn type_substitution_preserves_shared_subexpressions() {
    use nepl_core::types::TypeCtx;
    let mut ctx = TypeCtx::new();
    let elem = ctx.fresh_var(None);
    let shared = ctx.reference(elem, false);
    let pair = ctx.tuple(vec![shared, shared]);
    let concrete = ctx.i32();
    let r = ctx.reference(concrete, false);
    let expected = ctx.tuple(vec![r, r]);
    let actual = ctx.substitute(pair, &[(elem, concrete)].into());
    assert!(ctx.same_type(actual, expected), "{}", ctx.type_to_string(actual));
}

use harness::run_main_i32;
use nepl_core::diagnostic::{Diagnostic, Severity};
use nepl_core::diagnostic_codes::{DiagnosticCode, ParserDiagnosticCode, TypeDiagnosticCode};
use nepl_core::lexer::lex;
use nepl_core::parser::parse_tokens;
use nepl_core::span::FileId;
use nepl_core::typecheck::typecheck;
use nepl_core::{BuildProfile, CompileTarget};

fn program(declarations: &str, body: &str) -> String {
    format!(
        "#target core\n#entry main\n#no_prelude\n{declarations}\nfn main %fn void i32 \\void:\n    {body}\n"
    )
}

fn errors(src: &str) -> Vec<Diagnostic> {
    let parsed = parse_tokens(FileId(1), lex(FileId(1), src));
    let mut diagnostics = parsed.diagnostics;
    if !diagnostics.iter().any(|d| d.severity == Severity::Error) {
        let checked = typecheck(
            &parsed.module.unwrap(),
            CompileTarget::Wasm,
            BuildProfile::Debug,
            None,
        );
        diagnostics.extend(checked.diagnostics);
    }
    diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn assert_type_error(src: &str, expected: TypeDiagnosticCode) {
    let ds = errors(src);
    assert!(
        ds.iter().any(|d| d.code == DiagnosticCode::Type(expected)),
        "{src}\n{ds:#?}"
    );
}

#[test]
fn immutable_binding_points_to_mut_borrow_and_the_declaration() {
    let src = program("", "let x 1\n    let r &mut x\n    *r");
    let diagnostics = errors(&src);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let diagnostic = &diagnostics[0];
    let text = |span: nepl_core::span::Span| &src[span.start as usize..span.end as usize];
    assert_eq!(diagnostic.code, DiagnosticCode::Type(TypeDiagnosticCode::MutationImmutable));
    assert_eq!(text(diagnostic.primary.span), "&mut");
    assert!(diagnostic.secondary.iter().any(|label| {
        text(label.span) == "x" && label.span.start < diagnostic.primary.span.start
    }));
    assert!(diagnostic.helps.iter().any(|help| help.contains("let mut")));
}

#[test]
fn field_assignment_labels_the_wrong_value_and_the_selected_field() {
    let src = program(
        "struct Cell:\n    value %i32",
        "let mut c Cell 1\n    #intrinsic \"set_field\" c \"value\" true\n    0",
    );
    let diagnostics = errors(&src);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let diagnostic = &diagnostics[0];
    let text = |span: nepl_core::span::Span| &src[span.start as usize..span.end as usize];
    assert_eq!(diagnostic.code, DiagnosticCode::Type(TypeDiagnosticCode::AssignmentMismatch));
    assert_eq!(text(diagnostic.primary.span), "true");
    assert!(diagnostic.message.contains("bool"));
    assert!(diagnostic.secondary.iter().any(|label| {
        text(label.span) == "\"value\"" && label.message.as_ref().is_some_and(|s| s.contains("i32"))
    }));
}

#[test]
fn mutable_reborrow_points_to_the_operator_and_the_shared_reference() {
    let src = program(
        r"fn invalid %fn &i32 &mut i32 \item: &mut *item",
        "0",
    );
    let diagnostics = errors(&src);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic.code, DiagnosticCode::Type(TypeDiagnosticCode::MutationImmutable));
    let text = |span: nepl_core::span::Span| &src[span.start as usize..span.end as usize];
    assert_eq!(text(diagnostic.primary.span), "&mut");
    assert!(diagnostic.secondary.iter().any(|label| {
        text(label.span) == "item" && label.message.as_ref().is_some_and(|s| s.contains("&i32"))
    }));
    assert!(diagnostic.helps.iter().any(|help| help.contains("&*")));
}

const TYPES: &str = r"
enum Maybe<.T>:
    Some %.T
    None
struct Duo<.A, .B>:
    first %.A
    second %.B
";

#[test]
fn whitespace_separates_a_hole_from_the_expression() {
    for ty in ["%Maybe .", "%Maybe .Item"] {
        let src = program(TYPES, &format!("let v {ty} Maybe::Some 9\n    match v:\n        Maybe::Some x: x\n        Maybe::None: 0"));
        assert_eq!(run_main_i32(&src), 9, "{ty}");
    }
}

#[test]
fn holes_are_independent_even_in_the_same_application() {
    let src = program(
        TYPES,
        "let pair %Duo . . Duo 4 true\n    let a %. 1\n    let b %. true\n    if b a 0",
    );
    assert_eq!(run_main_i32(&src), 1);
    assert_type_error(
        &src.replace(". . Duo", ".T .T Duo"),
        TypeDiagnosticCode::GenericConstraintConflict,
    );
}

#[test]
fn unresolved_holes_point_to_the_annotation_and_do_not_wait_for_later_uses() {
    for hole in [".", ".Item"] {
        let src = program(
            TYPES,
            &format!("let v %Maybe {hole} Maybe::None\n    let w %Maybe i32 v\n    0"),
        );
        let ds = errors(&src);
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!(
            ds[0].code,
            DiagnosticCode::Type(TypeDiagnosticCode::GenericTypeArgsUnresolved)
        );
        let span = ds[0].primary.span;
        assert_eq!(&src[span.start as usize..span.end as usize], hole);
        assert!(!ds[0].helps.is_empty());
    }
}

#[test]
fn local_labels_reuse_an_identity_only_in_their_scope() {
    let other = r"fn other %fn void i32 \void:
    let value %.T 4
    value";
    let body = "let b %.T true\n    if b other 0";
    assert_eq!(run_main_i32(&program(other, body)), 4);
    assert_eq!(run_main_i32(&format!("{}{other}\n", program("", body))), 4);
    assert_eq!(
        run_main_i32(&program(
            "",
            &format!("{}\n    {body}", other.replace('\n', "\n    "))
        )),
        4
    );
    assert_type_error(
        &program("", "let a %.T 4\n    let b %.T true\n    a"),
        TypeDiagnosticCode::AnnotationMismatch,
    );
}

#[test]
fn a_label_does_not_shadow_a_type_with_the_same_spelling() {
    let src = program(
        TYPES,
        "let a %.Maybe 4\n    let v %Maybe . Maybe::Some true\n    a",
    );
    assert_eq!(run_main_i32(&src), 4);
}

#[test]
fn duplicate_binders_are_rejected_at_the_second_parameter() {
    let src = program(r"fn bad <.T, .T> %fn .T .T \x: x", "1");
    let ds = errors(&src);
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert_eq!(
        ds[0].code,
        DiagnosticCode::Parser(ParserDiagnosticCode::TypeExprInvalid)
    );
    assert!(ds[0].secondary[0].span.start < ds[0].primary.span.start);
}

#[test]
fn an_annotation_failure_does_not_change_the_type_of_later_uses() {
    let src = program("", "let v %i32 true\n    v");
    let ds = errors(&src);
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert_eq!(
        ds[0].code,
        DiagnosticCode::Type(TypeDiagnosticCode::AnnotationMismatch)
    );
    assert_eq!(ds[0].secondary.len(), 1);
}

#[test]
fn sibling_arms_do_not_leak_labels_but_inherit_the_parent() {
    let arms = r"match 0:
        0:
            let a %.T 4
            a
        _:
            let b %.T true
            if b 0 1";
    assert_eq!(run_main_i32(&program("", arms)), 4);
    assert_type_error(
        &program("", &format!("let outer %.T 4\n    {arms}")),
        TypeDiagnosticCode::AnnotationMismatch,
    );
}

#[test]
fn a_generic_parameter_cannot_be_chosen_by_the_body() {
    let call = "if id true 1 0";
    let sig = r"fn id <.T> %fn .T .T \x:";
    let good = format!("{sig}\n    let copy %. x\n    let same %.T copy\n    same");
    assert_eq!(run_main_i32(&program(&good, call)), 1);
    assert_type_error(
        &program(&format!("{sig} 42"), call),
        TypeDiagnosticCode::ReturnTypeMismatch,
    );
    assert_type_error(
        &program(&format!("{sig}\n    let a %.T 42\n    x"), call),
        TypeDiagnosticCode::AnnotationMismatch,
    );
    assert_type_error(
        &program(
            r"fn choose <.T, .U> %fn .T fn .U .T \a\b: b",
            "choose 1 true",
        ),
        TypeDiagnosticCode::ReturnTypeMismatch,
    );
}

#[test]
fn each_discard_has_its_own_type_and_never_shadows_a_binding() {
    let src = program(
        r"fn last %fn i32 fn bool fn i32 i32 \_\_\x: x",
        "let _ 42\n    let _ true\n    let _name 8\n    last 1 false _name",
    );
    assert_eq!(run_main_i32(&src), 8);
    assert_type_error(
        &src.replace("let _ 42", "let _ %bool 42"),
        TypeDiagnosticCode::AnnotationMismatch,
    );
}

#[test]
fn match_discards_a_payload_only_when_the_variant_has_one() {
    let src = program(
        TYPES,
        "match Maybe::Some 12:\n        Maybe::Some _: 3\n        Maybe::None: 4",
    );
    assert_eq!(run_main_i32(&src), 3);
    assert_type_error(
        &src.replace("Maybe::None:", "Maybe::None _:"),
        TypeDiagnosticCode::MatchPayloadBindingInvalid,
    );
}

#[test]
fn underscore_is_reserved_outside_binding_positions() {
    for src in [
        program("", "let _ 1\n    _"),
        program("", "let mut _ 1\n    set _ 2\n    3"),
        program(TYPES, "let v %Maybe _ Maybe::Some 1\n    0"),
        program("", "let v %._ 2\n    v"),
        program(r"fn _ %fn i32 i32 \x: x", "1"),
        program(r"fn bad <._> %fn i32 i32 \x: x", "1"),
    ] {
        let ds = errors(&src);
        assert!(
            ds.iter().any(|d| d.code
                == DiagnosticCode::Parser(ParserDiagnosticCode::IdentifierReservedKeyword)
                && d.message.contains("`_`")),
            "{src}\n{ds:#?}"
        );
    }
}

#[path = "type_labels/nested_functions.rs"]
mod nested_functions;

#[path = "type_labels/type_arguments.rs"]
mod type_arguments;

#[test]
fn field_type_arguments_report_the_exact_missing_or_extra_position() {
    for (annotation, offender, message) in [
        ("%Maybe", "", "needs 1 type argument, found 0"),
        ("%Duo i32", "", "needs 2 type arguments, found 1"),
        ("%Maybe i32 bool", "bool", "takes 1 type argument"),
        ("%Duo bool i32 Other", "Other", "takes 2 type arguments"),
    ] {
        let defs = format!("{TYPES}\nstruct Holder:\n    field {annotation}\n");
        let src = program(&defs, "0");
        let ds = errors(&src);
        let d = ds
            .iter()
            .find(|d| d.code == DiagnosticCode::Parser(ParserDiagnosticCode::TypeExprInvalid))
            .unwrap_or_else(|| panic!("{src}\n{ds:?}"));
        assert!(d.message.contains(message), "{d:?}");
        let expected_at = src.find(annotation).unwrap() + annotation.rfind(offender).unwrap();
        assert_eq!(d.primary.span.start as usize, expected_at, "{d:?}");
        assert!(!d.secondary.is_empty() && !d.helps.is_empty(), "{d:?}");
    }
}

#[test]
fn the_identifier_after_an_ungrouped_type_begins_the_value() {
    let defs = format!("{TYPES}\nfn make %fn i32 Maybe i32 \\x: Maybe::Some x");
    let src = program(
        &defs,
        r"let v %Maybe i32 make 8
    match v:
        Maybe::Some x: x
        Maybe::None: 0",
    );
    assert_eq!(run_main_i32(&src), 8);
}

#[test]
fn a_shadowed_struct_value_keeps_its_own_field_projection() {
    let src = program(
        r"struct Number:
    value %i32",
        r"let x Number 11
    block:
        let x Number 7
        x.value",
    );
    assert_eq!(run_main_i32(&src), 7);
}

#[test]
fn bad_integer_digits_point_to_the_digit_in_expressions_and_patterns() {
    for (literal, marker, base) in [
        ("0b102", "2", "base-2"),
        ("-0B2111", "2", "base-2"),
        ("0o89", "8", "base-8"),
        ("- 0Of", "f", "base-8"),
        ("0XFa_G", "_", "base-16"),
        ("0xG", "G", "base-16"),
    ] {
        for body in [
            literal.to_string(),
            format!("match 3:\n        {literal}:\n            1\n        _:\n            2"),
        ] {
            let src = program("// 日本語", &body);
            let ds = errors(&src);
            assert_eq!(ds.len(), 1, "{src}\n{ds:#?}");
            let diag = &ds[0];
            assert_eq!(
                diag.code,
                DiagnosticCode::Type(TypeDiagnosticCode::LiteralIntInvalid)
            );
            let span = diag.primary.span;
            assert_eq!(
                &src[span.start as usize..span.end as usize],
                marker,
                "{src}"
            );
            assert!(diag.message.contains(base));
            assert!(diag.helps[0].contains("`0`"));
        }
    }
}

#[test]
fn integer_range_and_empty_prefix_diagnostics_cover_the_literal() {
    for (literal, detail) in [
        ("-0o", "missing digits"),
        ("0B", "missing digits"),
        ("0x", "missing digits"),
        ("0X80000000", "range"),
        ("-0o20000000001", "range"),
        ("2147483648", "range"),
    ] {
        let src = program("", literal);
        let ds = errors(&src);
        assert_eq!(ds.len(), 1, "{src}\n{ds:#?}");
        let span = ds[0].primary.span;
        assert_eq!(&src[span.start as usize..span.end as usize], literal);
        assert!(ds[0].message.contains(detail), "{ds:#?}");
        assert!(!ds[0].helps.is_empty());
    }
}

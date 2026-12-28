use super::{compile_move_test, is_cell_diag};
use nepl_core::diagnostic::Diagnostic;
use nepl_core::diagnostic_codes::ResourceCellDiagnosticCode as Cell;

#[path = "loop_reachability.rs"]
mod loop_reachability;

const TOKEN: &str = r#"#entry main
#target wasi
#no_prelude
struct Token:
    value %i32

fn consume %fn Token unit \token:
    unit

fn inspect %fn &Token i32 \token:
    1

"#;

fn check(body: &str) -> (String, Vec<Diagnostic>) {
    let source = format!("{TOKEN}{body}");
    let diagnostics = compile_move_test(&source).expect_err("expected a moved value");
    (source, diagnostics)
}

fn assert_use_and_origins(source: &str, diagnostic: &Diagnostic, usage: &str, origins: &[usize]) {
    let span = diagnostic.primary.span;
    assert_eq!(&source[span.start as usize..span.end as usize], usage);
    let starts: Vec<_> = diagnostic
        .secondary
        .iter()
        .map(|label| {
            assert_eq!(label.span.file_id, span.file_id);
            assert!(label
                .message
                .as_deref()
                .is_some_and(|m| m.contains("moved")));
            label.span.start as usize
        })
        .collect();
    assert_eq!(starts, origins);
}

#[test]
fn failed_borrow_reports_the_direct_use_through_calls_and_branch_values() {
    for expr in [
        "inspect &token",
        "Token inspect &token",
        "if true:\n        then inspect &token\n        else 1",
    ] {
        let (source, errors) = check(&format!(
            r#"fn main %fn void i32 \void:
    let token Token 7
    consume token
    let _ {expr}
    0
"#
        ));
        assert_eq!(errors.len(), 1, "{errors:#?}");
        let error = &errors[0];
        assert!(is_cell_diag(error, Cell::Moved));
        let origin = source.find("consume token").unwrap() + "consume ".len();
        assert_use_and_origins(&source, error, "&token", &[origin]);
        assert_eq!(error.secondary[0].span.end as usize, origin + "token".len());
    }
}

#[test]
fn failed_borrows_of_distinct_arguments_keep_both_origins() {
    let (source, errors) = check(
        r#"fn inspect_pair %fn &Token fn &Token i32 \first\second:
    1

fn main %fn void i32 \void:
    let first Token 4
    let second Token 3
    consume first
    consume second
    let _ inspect_pair &first &second
    0
"#,
    );
    assert_eq!(errors.len(), 2, "{errors:#?}");
    for (error, name) in errors.iter().zip(["first", "second"]) {
        assert!(is_cell_diag(error, Cell::Moved));
        let origin = source.find(&format!("consume {name}")).unwrap() + "consume ".len();
        assert_use_and_origins(&source, error, &format!("&{name}"), &[origin]);
    }
}

#[test]
fn reinitialization_resets_the_origin_and_failed_reads_preserve_it() {
    let (source, errors) = check(
        r#"fn main %fn void i32 \void:
    let mut token Token 4
    consume token
    set token Token 3
    consume token
    consume token
    let _ inspect &token
    0
"#,
    );
    assert_eq!(errors.len(), 2, "{errors:#?}");
    let origin = source.match_indices("consume token").nth(1).unwrap().0 + "consume ".len();
    for (error, usage) in errors.iter().zip(["token", "&token"]) {
        assert!(is_cell_diag(error, Cell::Moved));
        assert_use_and_origins(&source, error, usage, &[origin]);
    }
}

#[test]
fn only_branches_that_move_the_value_contribute_origins() {
    for (alternative, code) in [
        ("unit", Cell::PossiblyMoved),
        ("consume token", Cell::Moved),
    ] {
        let (source, errors) = check(&format!(
            r#"fn test %fn bool unit \flag:
    let token Token 7
    if flag:
        then consume token
        else {alternative}
    let _ inspect &token
    unit

fn main %fn void i32 \void:
    test false
    0
"#
        ));
        assert_eq!(errors.len(), 1, "{errors:#?}");
        assert!(is_cell_diag(&errors[0], code), "{errors:#?}");
        let origins: Vec<_> = source
            .match_indices("consume token")
            .map(|(at, _)| at + "consume ".len())
            .collect();
        assert_use_and_origins(&source, &errors[0], "&token", &origins);
    }
}

#[test]
fn match_keeps_the_move_origin_from_a_single_arm() {
    let (source, errors) = check(
        r#"enum Branch:
    First
    Other

fn test %fn Branch unit \flag:
    let token Token 7
    match flag:
        First:
            consume token
        Other:
            unit
    let _ inspect &token
    unit

fn main %fn void i32 \void:
    test Branch::First
    0
"#,
    );
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(is_cell_diag(&errors[0], Cell::PossiblyMoved));
    let origin = source.find("consume token").unwrap() + "consume ".len();
    assert_use_and_origins(&source, &errors[0], "&token", &[origin]);
}

#[test]
fn partial_move_names_the_field_access_and_keeps_the_owner_distinct() {
    let mut source = TOKEN.replace(
        "#no_prelude",
        "#no_prelude\n#import \"core/field\" as field",
    );
    source.push_str(
        r#"struct Pair:
    left %Token
    right %Token

fn inspect_pair %fn &Pair i32 \pair:
    1

fn main %fn void i32 \void:
    let pair Pair Token 1 Token 2
    consume field::get pair "left"
    let _ inspect_pair &pair
    0
"#,
    );
    let errors = compile_move_test(&source).unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let error = &errors[0];
    assert!(is_cell_diag(error, Cell::Moved));
    assert!(error.message.contains("part of it"));
    let selection = "field::get pair \"left\"";
    let origin = source.find(selection).unwrap();
    assert_use_and_origins(&source, error, "&pair", &[origin]);
    assert_eq!(
        error.secondary[0].span.end as usize,
        origin + selection.len()
    );
}

#[test]
fn failed_initializers_report_the_source_and_preserve_its_origin() {
    for (body, usage) in [
        ("let bad token\n    let next bad\n    next.value", "token"),
        ("let bad token\n    inspect &bad", "token"),
        ("let bad inspect &token\n    bad", "&token"),
        (
            "let mut bad token\n    if false:\n        then: set bad Token 2\n        else: unit\n    bad.value",
            "token",
        ),
        (
            "let mut bad token\n    while false:\n        do: set bad Token 2\n    bad.value",
            "token",
        ),
    ] {
        let (source, errors) = check(&format!(
            r#"fn main %fn void i32 \void:
    let token Token 1
    consume token
    {body}
"#
        ));
        assert_eq!(errors.len(), 1, "{errors:#?}");
        assert!(is_cell_diag(&errors[0], Cell::Moved));
        let origin = source.find("consume token").unwrap() + "consume ".len();
        assert_use_and_origins(&source, &errors[0], usage, &[origin]);
    }
}

#[test]
fn distinct_failed_reads_of_the_same_source_are_both_reported() {
    let (source, errors) = check(
        r#"fn main %fn void i32 \void:
    let token Token 1
    consume token
    let bad token
    let again token
    let _ bad.value
    again.value
"#,
    );
    assert_eq!(errors.len(), 2, "{errors:#?}");
    let origin = source.find("consume token").unwrap() + "consume ".len();
    for (error, declaration) in errors.iter().zip(["let bad ", "let again "]) {
        assert!(is_cell_diag(error, Cell::Moved));
        assert_use_and_origins(&source, error, "token", &[origin]);
        let expected = source.find(declaration).unwrap() + declaration.len();
        assert_eq!(error.primary.span.start as usize, expected);
    }
}

#[test]
fn unrelated_moves_and_reinitialized_bindings_keep_their_own_origins() {
    let (source, errors) = check(
        r#"fn main %fn void i32 \void:
    let first Token 1
    let second Token 2
    consume first
    consume second
    let mut pending first
    let _ pending.value
    let _ inspect &second
    set pending Token 3
    consume pending
    inspect &pending
"#,
    );
    assert_eq!(errors.len(), 3, "{errors:#?}");
    for (error, usage) in errors.iter().zip(["first", "&second", "&pending"]) {
        assert!(is_cell_diag(error, Cell::Moved));
        let name = usage.trim_start_matches('&');
        let origin = source.find(&format!("consume {name}")).unwrap() + "consume ".len();
        assert_use_and_origins(&source, error, usage, &[origin]);
    }
}

#[test]
fn a_failed_borrow_does_not_hide_an_independent_uninitialized_load() {
    let mut source = TOKEN.replace(
        "#no_prelude",
        r#"#no_prelude
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/mem/allocator" as *
#import "core/mem/raw" as *"#,
    );
    source.push_str(
        r#"fn main %impure fn void i32 \void:
    let token Token 1
    consume token
    let _ inspect &token
    let p mem_ptr_wrap<Token> 16
    let q mem_ptr_add p 8
    store mem_ptr_addr p Token 7
    consume load mem_ptr_addr p
    consume load mem_ptr_addr q
    0
"#,
    );
    let with_binding = source.replace("let _ inspect &token", "let bad inspect &token\n    let _ bad");
    for source in [&source, &with_binding] {
        let errors = super::compile_raw_memory_boundary_move_test(source).unwrap_err();
        assert_eq!(errors.len(), 2, "{errors:#?}");
        assert!(is_cell_diag(&errors[0], Cell::Moved));
        assert!(is_cell_diag(&errors[1], Cell::Uninit));
        assert_eq!(
            errors[1].primary.span.start as usize,
            source.find("load mem_ptr_addr q").unwrap()
        );
        assert!(errors[1].secondary.is_empty());
    }
}

#[test]
fn only_paths_that_reach_the_use_contribute_move_sites() {
    for (guard, tail, arm) in [
        ("true", "", 0),
        ("false", "", 1),
        ("flag", "\n            #intrinsic \"unreachable\"", 1),
    ] {
        let (source, errors) = check(&format!(
            r#"fn test %fn bool unit \flag:
    let token Token 7
    if {guard}:
        then:
            consume token{tail}
        else consume token
    let _ inspect &token
    unit

fn main %fn void i32 \void:
    test false
    0
"#
        ));
        assert_eq!(errors.len(), 1, "{errors:#?}");
        let origin = source.match_indices("consume token").nth(arm).unwrap().0 + "consume ".len();
        assert_use_and_origins(&source, &errors[0], "&token", &[origin]);
    }
}

#[test]
fn each_borrow_escaping_a_local_field_is_reported_at_its_origin_once() {
    for (body, origins) in [
        ("&token.value", vec!["&token.value"]),
        ("if true:\n        then &token.value\n        else &other.value",
         vec!["&token.value", "&other.value"]),
    ] {
        let (source, diagnostics) = check(&format!(
            r#"fn leak %fn void &i32 \void:
    let token Token 11
    let other Token 12
    {body}

fn main %fn void i32 \void:
    let _ leak
    0
"#
        ));
        let mut sites = diagnostics
            .iter()
            .filter(|diagnostic| super::is_return_escape_diag(diagnostic))
            .map(|diagnostic| {
                let span = diagnostic.primary.span;
                assert!(diagnostic.secondary.is_empty());
                &source[span.start as usize..span.end as usize]
            })
            .collect::<Vec<_>>();
        sites.sort_unstable();
        let mut expected = origins;
        expected.sort_unstable();
        assert_eq!(sites, expected, "{diagnostics:#?}");
    }
}

#[test]
fn invalid_dynamic_field_borrow_does_not_change_the_binding_to_a_value() {
    use nepl_core::diagnostic_codes::{DiagnosticCode, TypeDiagnosticCode};
    let source = r#"#entry main
#target wasi
#no_prelude
#import "core/field" as field

fn main %fn void i32 \void:
    let pair Tuple:
        3
        37
    let index 1
    let selected &field::get pair index
    *selected
"#;
    let diagnostics = compile_move_test(source).unwrap_err();
    let errors: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.severity == nepl_core::diagnostic::Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{diagnostics:#?}");
    assert_eq!(errors[0].code, DiagnosticCode::Type(TypeDiagnosticCode::FieldInvalidAccess));
    let span = errors[0].primary.span;
    assert_eq!(&source[span.start as usize..span.end as usize], "index");
}

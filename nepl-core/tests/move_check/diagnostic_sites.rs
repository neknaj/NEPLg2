use super::{compile_move_test, is_cell_diag};
use nepl_core::diagnostic::Diagnostic;
use nepl_core::diagnostic_codes::ResourceCellDiagnosticCode as Cell;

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
    let pair Pair (Token 1) (Token 2)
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
    let errors = super::compile_raw_memory_boundary_move_test(&source).unwrap_err();
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert!(is_cell_diag(&errors[0], Cell::Moved));
    assert!(is_cell_diag(&errors[1], Cell::Uninit));
    assert_eq!(
        errors[1].primary.span.start as usize,
        source.find("load mem_ptr_addr q").unwrap()
    );
    assert!(errors[1].secondary.is_empty());
}

#[test]
fn only_paths_that_reach_the_use_contribute_move_sites() {
    for (guard, tail, arm) in [
        ("true", "", 0),
        ("false", "", 1),
        ("flag", "\n            #intrinsic \"unreachable\" <> ()", 1),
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

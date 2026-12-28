mod harness;
use harness::run_main_i32;
use nepl_core::diagnostic::{Diagnostic, Severity};
use nepl_core::lexer::lex;
use nepl_core::parser::parse_tokens;
use nepl_core::span::FileId;
use nepl_core::typecheck::typecheck;
use nepl_core::{BuildProfile, CompileTarget};

#[test]
fn block_sl_basic_literal() {
    let src = r#"
#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    block 10
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 10);
}

#[test]
fn block_sl_basic_arithmetic() {
    let src = r#"
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    block add 1 2
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 3);
}

#[test]
fn block_sl_with_let() {
    let src = r#"
#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    block let x 10; x
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 10);
}

#[test]
fn block_sl_multiple_stmts() {
    let src = r#"
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    block let x 1; let y 2; add x y
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 3);
}

#[test]
fn block_sl_nested() {
    let src = r#"
#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    block block 5
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 5);
}

#[test]
fn block_sl_nested_in_multiline() {
    let src = r#"
#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    block:
        block 10
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 10);
}

#[test]
fn block_sl_arg_position() {
    let src = r#"
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    add 1 block 2
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 3);
}

#[test]
fn block_sl_arg_position_complex() {
    let src = r#"
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let x block 1
    let y block 2
    add x y
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 3);
}

#[test]
fn block_sl_if_branch() {
    let src = r#"
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    if true:
        then: block 1
        else: block 2
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 1);
}

#[test]
fn block_sl_while_body() {
    let src = r#"
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let mut i 0
    // while lt i 5 (block set i add i 1) と解釈され、正しい
    while lt i 5 block set i add i 1
    i
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 5);
}

#[test]
fn block_sl_semicolon_unit() {
    let src = r#"
#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    block 1;
    0
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 0);
}

#[test]
fn block_sl_shadowing() {
    let src = r#"
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    let x 1
    let y block let x 2; x
    if eq x 1 y 0
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 2);
}

#[test]
fn block_sl_mutation() {
    let src = r#"
#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    let mut x 1
    block set x 2
    x
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 2);
}

#[test]
fn block_sl_type_annotated() {
    let src = r#"
#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    %i32 block 10
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 10);
}

#[test]
fn block_sl_tuple_element() {
    let src = r#"
#entry main
#indent 4
#target core
#import "core/field" as *

fn main %fn void i32 \void:
    let t Tuple:
        block 1
        block 2
    get t 1
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 2);
}

#[test]
fn block_sl_pipe_source() {
    let src = r#"
#entry main
#indent 4
#target core
#import "core/math" as *

fn main %fn void i32 \void:
    block 1 |> add 2
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 3);
}

#[test]
fn block_sl_match_arm() {
    let src = r#"
#entry main
#indent 4
#target core
#import "core/mem" as *

enum E: A

fn main %fn void i32 \void:
    match E::A:
        A: block 10
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 10);
}

#[test]
fn block_sl_trailing_comment() {
    let src = r#"
#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    block 1 // comment
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 1);
}

#[test]
fn block_sl_empty_ish() {
    let src = r#"
#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    block unit
    0
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 0);
}

#[test]
fn block_sl_deeply_nested() {
    let src = r#"
#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    block block block 99
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 99);
}

fn body_errors(src: &str) -> Vec<Diagnostic> {
    let file = FileId(1);
    let parsed = parse_tokens(file, lex(file, src));
    let diagnostics = if parsed.diagnostics.iter().any(|d| d.severity == Severity::Error) {
        parsed.diagnostics
    } else {
        typecheck(
            &parsed.module.unwrap(),
            CompileTarget::Wasm,
            BuildProfile::Debug,
            None,
        )
        .diagnostics
    };
    diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn assert_error(body: &str, code: &str, at: &str) {
    let src = format!(
        "#entry f\n#target core\n#no_prelude\nfn combine %fn i32 fn i32 i32 \\a\\b: b\nfn f %fn i32 i32 \\x: {body}\n"
    );
    let errors = body_errors(&src);
    let start = src.rfind(at).unwrap();
    let first = errors.first().unwrap_or_else(|| panic!("accepted `{body}`"));
    assert_eq!(first.code.as_str(), code, "{body}: {errors:?}");
    let span = first.primary.span;
    assert_eq!(span.start as usize, start, "{body}: {errors:?}");
    assert_eq!(span.end as usize, start + at.len(), "{body}: {errors:?}");
}

#[test]
fn literal_does_not_hide_trailing_names() {
    for (body, name) in [
        ("1_000", "_000"),
        ("-1_000", "_000"),
        ("1.5_0", "_0"),
        ("true unknown", "unknown"),
        ("'a' unknown", "unknown"),
        ("\"あ\" unknown", "unknown"),
        ("1 unknown", "unknown"),
        ("1; unknown", "unknown"),
        ("1 unknown; 2", "unknown"),
        ("\n    1_000", "_000"),
    ] {
        assert_error(body, "resolve.identifier.undefined", name);
    }
}

#[test]
fn extra_value_points_to_first_unused_operand() {
    for (body, at) in [
        ("1 x", "x"),
        ("1 2 3", "2"),
        ("1 -2", "-2"),
        ("let y 1 x; y", "x"),
        ("combine 1 2 x", "x"),
        ("combine 1 x 2", "2"),
        ("1 2", "2"),
        ("match 1 2:\n    _: 3", "2"),
        ("combine block 1 block 2", "block 2"),
    ] {
        assert_error(body, "type.stack.extra_values", at);
    }
}

#[test]
fn layout_marker_cannot_terminate_an_explicit_block() {
    assert_error("if true block 1 else block 2", "parser.token.unexpected", "else");
    assert_error("1 else", "parser.token.unexpected", "else");
    assert_error("(1; 2)", "parser.parentheses_not_allowed", "(");
}

#[test]
fn single_line_boundaries_preserve_each_statement_and_branch() {
    for (body, expected) in [
        ("1; 2", 2),
        ("1;;; -2", -2),
        ("let x 3; x; 2", 2),
        ("block 1; 2", 2),
        ("block block 1; 2", 2),
        ("combine 8 block 1; 2", 2),
        ("if true: then: 16 else: 0", 16),
        ("if false: then: 16 else: 0", 0),
        ("if: cond: true then: 16 else: 0", 16),
        ("if true: then: combine 1 2 else: 0", 2),
        ("if false: then: 1 else: block 2", 2),
        ("1 |> combine 2", 2),
    ] {
        let src = format!(
            "#entry main\n#target core\n#no_prelude\nfn combine %fn i32 fn i32 i32 \\a\\b: b\nfn main %fn void i32 \\void: {body}\n"
        );
        assert_eq!(run_main_i32(&src), expected, "{body}");
    }
}

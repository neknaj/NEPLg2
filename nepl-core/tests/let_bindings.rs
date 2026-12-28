mod harness;

use harness::run_main_i32;
use nepl_core::diagnostic::{Diagnostic, Severity};
use nepl_core::diagnostic_codes::{DiagnosticCode, TypeDiagnosticCode};
use nepl_core::lexer::lex;
use nepl_core::parser::parse_tokens;
use nepl_core::span::FileId;
use nepl_core::typecheck::typecheck;
use nepl_core::{BuildProfile, CompileTarget};

fn program(body: &str) -> String {
    format!("#entry main\n#target core\n#no_prelude\nfn main %fn void i32 \\void:\n    {body}\n")
}

fn with_copy(src: &str) -> String {
    src.replace(
        "#no_prelude",
        "#no_prelude\n#import \"core/traits/copy/primitive\" as *",
    )
}

fn errors(body: &str) -> Vec<Diagnostic> {
    source_errors(&program(body))
}

fn source_errors(src: &str) -> Vec<Diagnostic> {
    let file = FileId(1);
    let parsed = parse_tokens(file, lex(file, src));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let checked = typecheck(
        &parsed.module.unwrap(),
        CompileTarget::Wasm,
        BuildProfile::Debug,
        None,
    );
    checked
        .diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

#[test]
fn set_and_indirect_calls_use_the_local_binding_signature() {
    for declaration in [
        r"fn size %fn void i32 \void:
    99",
        r"fn size %fn i32 fn i32 i32 \a\b:
    a",
        r"fn size %fn str fn str str \s\other:
    s
fn size %fn i32 fn i32 i32 \a\b:
    b",
    ] {
        let src = format!(
            r#"#entry main
#target core
#no_prelude
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *

{declaration}

fn inc %fn i32 i32 \n:
    add n 1

fn count %fn void i32 \void:
    let mut size 0
    while lt size 3:
        do:
            set size add size 1
    set size 5 |> inc
    size

fn main %fn void i32 \void:
    let size %fn i32 i32 @inc
    let first size count
    first |> size
"#
        );
        assert_eq!(run_main_i32(&with_copy(&src)), 8, "{declaration}");
    }
}

#[test]
fn explicit_arguments_do_not_redirect_a_local_function_value() {
    let generic = r"fn keep <.T> %fn .T .T \x: x";
    let second = r"fn keep <.T> %fn bool bool \x: x";
    for declarations in [
        String::new(),
        generic.to_string(),
        format!("{generic}\n{second}"),
        format!("{second}\n{generic}"),
    ] {
        let header = format!(
            r"#entry main
#target core
#no_prelude
{declarations}
fn constant %fn i32 i32 \_: 19
fn main %fn void i32 \void:
    let keep %fn i32 i32 @constant
    "
        );
        for body in ["keep 5", "5 |> keep", "let f @keep\n    f 5", "let f %fn i32 i32 keep\n    f 5"] {
            let source = format!("{header}{body}\n");
            assert_eq!(run_main_i32(&source), 19, "{source}");
        }
        for body in [
            "keep<i32> 5",
            "5 |> keep<i32>",
            "let f @keep<i32>\n    f 5",
            "let f %fn i32 i32 keep<i32>\n    f 5",
        ] {
            let source = format!("{header}{body}\n");
            let ds = source_errors(&source);
            assert_eq!(ds.len(), 1, "{source}\n{ds:#?}");
            assert_eq!(ds[0].code, DiagnosticCode::Type(TypeDiagnosticCode::VariableTypeArgsNotAllowed));
            let at = source.rfind("keep<i32>").unwrap();
            let span = ds[0].primary.span;
            assert_eq!((span.start as usize, span.end as usize), (at, at + 4), "{source}");
        }
    }
}

#[test]
fn a_scalar_does_not_displace_a_generic_call() {
    let src = r"#entry main
#target core
#no_prelude
fn keep <.T> %fn .T .T \x: x
fn main %fn void i32 \void:
    let keep 19
    keep<i32> 5
";
    assert_eq!(run_main_i32(src), 5);
}

#[test]
fn qualified_import_does_not_change_the_arity_of_set() {
    let src = r#"#entry main
#target core
#no_prelude
#import "core/math/i32/arith" as arithmetic

fn main %fn void i32 \void:
    let mut add 1
    set add arithmetic::add add 2
    add
"#;
    assert_eq!(run_main_i32(src), 3);
}

#[test]
fn immutable_initializers_are_available_at_the_first_use() {
    for body in [
        "let y %i32 x\n    let x %i32 5\n    y",
        "let y x\n    let x z\n    let z 5\n    y",
        "let y:\n        x\n    let x 5\n    y",
        "let y if true x 0\n    let x 5\n    y",
        "let y read\n    fn read %fn void i32 \\void: x\n    let x 5\n    y",
        "fn read %fn void i32 \\void: x\n    let y read\n    let x 5\n    y",
        "let y f 5\n    let f %fn i32 i32 @id\n    fn id %fn i32 i32 \\x: x\n    y",
    ] {
        assert_eq!(run_main_i32(&program(body)), 5, "{body}");
    }
}

#[test]
fn hoisting_keeps_each_initializer_and_the_result_in_the_right_place() {
    let src = program(
        r"fn use_value %fn void unit \void:
        let first last
        19
        let last 14
    use_value
    5",
    );
    assert_eq!(run_main_i32(&src), 5);
    let src = program(
        r"let x 5
    let x:
        x
    x",
    );
    assert_eq!(run_main_i32(&src), 5);
    let src = program(
        r"let mut n 1
    let a %i32 later
    set n 2
    let b %i32 later
    let later %i32 n
    if true b a",
    );
    assert_eq!(run_main_i32(&with_copy(&src)), 1);
    let src = program(
        r"let mut n 1
    set n 2
    let y %i32 x
    let x n
    y",
    );
    assert_eq!(run_main_i32(&src), 2);
}

#[test]
fn declarations_shadow_without_reusing_the_preceding_binding() {
    for body in [
        "let x 1\n    let x true\n    if x 5 6",
        "let mut x 1\n    let x true\n    if x 5 6",
        "let x true\n    let mut x 1\n    set x 5\n    x",
        "let x 5\n    let x x\n    x",
        "let x 5\n    let y read\n    let x 1\n    fn read %fn void i32 \\void: x\n    y",
    ] {
        let expected = if body.contains("fn read") { 1 } else { 5 };
        assert_eq!(run_main_i32(&program(body)), expected, "{body}");
    }
}

#[test]
fn immutable_assignment_identifies_the_target_and_its_declaration_once() {
    for rhs in ["7", "if true:\n        then: 7\n        else: 0"] {
        let body = format!("let slot 0\n    set slot {rhs}\n    slot");
        let src = program(&body);
        let diagnostics = errors(&body);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        let diagnostic = &diagnostics[0];
        assert_eq!(diagnostic.code, DiagnosticCode::Type(TypeDiagnosticCode::MutationImmutable));
        let target = diagnostic.primary.span;
        assert_eq!(target.start as usize, src.find("set slot").unwrap() + 4);
        assert_eq!(&src[target.start as usize..target.end as usize], "slot");
        assert!(diagnostic.secondary.iter().any(|label|
            label.span.start as usize == src.find("let slot").unwrap() + 4));
        assert!(diagnostic.helps.iter().any(|help| help.contains("let mut")));
    }
}

#[test]
fn immutable_assignment_preserves_independent_type_errors() {
    let diagnostics = errors("let slot 0\n    set slot false\n    slot");
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    for code in [TypeDiagnosticCode::MutationImmutable, TypeDiagnosticCode::AssignmentMismatch] {
        assert!(diagnostics.iter().any(|d| d.code == DiagnosticCode::Type(code)));
    }
}

#[test]
fn recursive_initialization_is_a_source_error() {
    for body in [
        "let a %i32 b\n    let b %i32 a\n    a",
        "let a b\n    let b a\n    0",
        "let a %i32 read\n    fn read %fn void i32 \\void: a\n    a",
    ] {
        let ds = errors(body);
        assert!(
            ds.iter().any(|d| d.message.contains("cycle")
                && !d.secondary.is_empty()
                && !d.helps.is_empty()),
            "{body}: {ds:?}"
        );
    }
}

#[test]
fn a_later_let_preserves_the_meaning_of_visible_names() {
    let header = r"#entry main
#target core
#no_prelude
fn produce %fn void i32 \void: 7
fn read %fn i32 i32 \x: x
";
    for body in [
        "let n produce\n    let produce false\n    if produce 0 n",
        "let n %i32 produce\n    let produce false\n    if produce 0 n",
        "let produce produce\n    produce",
        "let n read produce\n    let produce false\n    if produce 0 n",
        "let n produce |> read\n    let produce false\n    if produce 0 n",
        "let f @read\n    let read false\n    if read 0 f 7",
        "let f %fn i32 i32 read\n    let read false\n    if read 0 f 7",
        "let n read 7\n    let read %fn bool bool @same\n    if read true n 0",
    ] {
        let source = format!("{header}fn same %fn bool bool \\b: b\nfn main %fn void i32 \\void:\n    {body}\n");
        assert_eq!(run_main_i32(&source), 7, "{body}");
    }
}

#[test]
fn a_later_binding_in_a_nested_block_does_not_replace_an_outer_value() {
    let source = program("let n 7\n    block:\n        let first n\n        let n false\n        if n 0 first");
    assert_eq!(run_main_i32(&source), 7);
}

#[test]
fn a_forward_reference_cannot_advance_a_mutable_declaration() {
    assert!(!errors("let a %i32 later\n    let mut later 5\n    a").is_empty());
    let ds = errors("let a %i32 later\n    let mut n 5\n    let later %i32 n\n    a");
    assert!(
        ds.iter()
            .any(|d| d.message.contains("mutable") && !d.secondary.is_empty()),
        "{ds:?}"
    );
}

#[test]
fn overloads_in_call_position_and_a_scalar_parameter_can_share_a_name() {
    let header = r"#entry main
#target core
#no_prelude
fn take %fn i32 fn bool i32 \x\_: x
fn take %fn bool fn i32 i32 \_\n: n
";
    for expression in [
        "take take true",
        "let y take take true\n    y",
        "take |> take true",
    ] {
        let src = format!("{header}fn echo %fn i32 i32 \\take:\n    {expression}\nfn main %fn void i32 \\void: echo 8\n");
        assert_eq!(run_main_i32(&src), 8, "{expression}");
    }
}

#[test]
fn gates_exclude_inactive_lets_from_hoisting_and_the_return_type() {
    let src = program("let y x\n    #if[target=llvm]\n    let x true\n    let x 5\n    y\n    #if[target=llvm]\n    false");
    assert_eq!(run_main_i32(&src), 5);
    let ds = errors("let y x\n    #if[target=llvm]\n    let x 8\n    0");
    assert!(
        ds.iter()
            .any(|d| d.message.contains("undefined identifier")),
        "{ds:?}"
    );
}

#[test]
fn forward_record_projection_uses_the_declared_type() {
    let src = program("let n pair.value\n    let pair %Number Number 7\n    n")
        .replace("fn main", "struct Number:\n    value %i32\nfn main");
    assert_eq!(run_main_i32(&src), 7);
}

#[test]
fn inference_for_a_forward_call_uses_the_initializer() {
    let src = program("let y f 5\n    let f @id\n    fn id %fn i32 i32 \\x: x\n    y");
    assert_eq!(run_main_i32(&src), 5);
}

#[test]
fn earlier_uses_do_not_determine_generic_instantiation() {
    let ds = errors("let x %fn i32 i32 f\n    let f @id\n    fn id <.T> %fn .T .T \\x: x\n    x 5");
    assert!(
        ds.iter().any(|d| d.message.contains("cannot infer")),
        "{ds:?}"
    );
}

#[test]
fn a_forward_reference_constrains_the_inferred_initializer() {
    for body in [
        "let a %i32 later\n    let later true\n    a",
        "let a %i32 b\n    let b later\n    let later true\n    0",
        "fn read %fn void i32 \\void: later\n    let later true\n    0",
    ] {
        let src = program(body);
        let ds = errors(body);
        assert_eq!(ds.len(), 1, "{body}: {ds:?}");
        let diagnostic = &ds[0];
        assert_eq!(diagnostic.code.as_str(), "type.assignment.mismatch");
        let primary = diagnostic.primary.span;
        assert_eq!(&src[primary.start as usize..primary.end as usize], "true");
        assert_eq!(diagnostic.secondary[0].span.start as usize, src.find("later").unwrap());
        assert!(diagnostic.message.contains("i32") && diagnostic.message.contains("bool"));
    }
}

#[test]
fn inferred_types_flow_through_forward_aliases_and_stop_at_shadowing() {
    let ds = errors("let a b\n    let b true\n    a");
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(ds[0].code.as_str(), "type.return.mismatch");
    for body in [
        "let a %i32 b\n    let b c\n    let c 7\n    a",
        "let a %i32 b\n    let b 7\n    let b true\n    a",
        "let a b\n    let b 7\n    let c %bool block let b true; b\n    a",
    ] {
        assert_eq!(run_main_i32(&program(body)), 7);
    }
}

#[test]
fn a_non_copy_forward_read_moves_once() {
    let src = program("let first later\n    let later 5\n    first");
    assert_eq!(run_main_i32(&src), 5);
}

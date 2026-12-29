mod harness;
use harness::run_main_i32;

use nepl_core::diagnostic_codes::{DiagnosticCode, TypeDiagnosticCode};
use nepl_core::error::CoreError;
use nepl_core::span::FileId;
use nepl_core::{compile_wasm, CompileOptions, CompileTarget};

fn compile_err(src: &str) {
    let result = compile_wasm(
        FileId(0),
        src,
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            verbose: false,
            profile: None,
            test_mode: false,
        },
    );
    assert!(result.is_err(), "expected error, got {:?}", result);
}

fn compile_err_has_type_code(src: &str, code: TypeDiagnosticCode) {
    let result = compile_wasm(
        FileId(0),
        src,
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            verbose: false,
            profile: None,
            test_mode: false,
        },
    );
    let CoreError::Diagnostics(diags) = result.expect_err("expected diagnostics") else {
        panic!("expected diagnostics");
    };
    assert!(
        diags
            .iter()
            .any(|diag| diag.code == DiagnosticCode::Type(code)),
        "missing type diagnostic {:?}: {:?}",
        code,
        diags
    );
}

#[test]
fn generics_fn_identity_multi_instantiation() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/math" as *

fn id <.T> %fn .T .T \x:
    x

fn main %fn void i32 \void:
    let a %i32 id 7
    let b %bool id true
    if b:
        add a 1
        else:
            a
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 8);
}

#[test]
fn generics_enum_option_and_match() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/mem" as *

enum TestOption<.T>:
    None
    Some <.T>

fn is_some <.T> %fn TestOption .T bool \o:
    match o:
        Some v:
            true
        None:
            false

fn main %fn void i32 \void:
    let a %TestOption i32 TestOption::Some 5
    let b %TestOption bool TestOption::None
    let _nested %TestOption TestOption i32 TestOption::Some TestOption::Some 1
    let x %bool is_some a
    let y %bool is_some b
    %i32 if:
        cond:
            x
        then:
            if y 10 20
        else:
            30
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 20);
}

#[test]
fn generics_struct_pair_construction() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/mem" as *
#import "core/math" as *

struct Pair<.A,.B>:
    first <.A>
    second <.B>

fn take_ab %fn Pair i32 bool i32 \p:
    10

fn take_ba %fn Pair bool i32 i32 \p:
    20

fn main %fn void i32 \void:
    let p1 %Pair i32 bool Pair 1 true
    let p2 %Pair bool i32 Pair false 2
    add take_ab p1 take_ba p2
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 30);
}

#[test]
fn generics_param_requires_dot() {
    let src = r#"
#entry main
#indent 4
#target wasm

fn id %T %fn T T \x:
    x

fn main %fn void i32 \void:
    0
"#;

    compile_err(src);
}

#[test]
fn generics_enum_param_requires_dot() {
    let src = r#"
#entry main
#indent 4
#target wasm

enum TestOption<T>:
    None
    Some <T>

fn main %fn void i32 \void:
    0
"#;

    compile_err(src);
}

#[test]
fn generics_struct_param_requires_dot() {
    let src = r#"
#entry main
#indent 4
#target wasm

struct Pair<T,U>:
    a <T>
    b <U>

fn main %fn void i32 \void:
    0
"#;

    compile_err(src);
}

#[test]
fn generics_enum_payload_arithmetic() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/mem" as *
#import "core/math" as *

enum TestOption<.T>:
    None
    Some <.T>

fn bump %fn TestOption i32 i32 \o:
    match o:
        Some v:
            add v 1
        None:
            0

fn main %fn void i32 \void:
    bump TestOption::Some 9
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 10);
}

#[test]
fn generics_multi_type_params_function() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/math" as *

fn first <.A,.B> %fn .A fn .B .A \a\b:
    a

fn main %fn void i32 \void:
    let x %i32 first 3 true
    let y %bool first false 7
    if y:
        add x 1
        else:
            x
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 3);
}

#[test]
fn generics_enum_none_typed_by_ascription() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/mem" as *

enum TestOption<.T>:
    None
    Some <.T>

fn is_none %fn TestOption i32 bool \o:
    match o:
        None:
            true
        Some v:
            false

fn main %fn void i32 \void:
    let n %TestOption i32 TestOption::None
    if is_none n 1 0
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 1);
}

#[test]
fn generics_make_none_from_context() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/mem" as *

enum TestOption<.T>:
    None
    Some <.T>

fn make_none <.T> %fn void TestOption .T \void:
    TestOption::None

fn main %fn void i32 \void:
    let x %TestOption i32 make_none
    match x:
        None:
            1
        Some v:
            0
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 1);
}

#[test]
fn generics_expected_result_context_checks_char_argument_before_inference() {
    let src = r#"
#entry main
#indent 4
#target wasm

fn id <.T> %fn .T .T \x:
    x

fn main %fn void i32 \void:
    let _b %u8 id '\x02'
    1
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 1);
}

#[test]
fn generics_generic_calls_generic() {
    let src = r#"
#entry main
#indent 4
#target wasm

fn id <.T> %fn .T .T \x:
    x

fn wrap <.U> %fn .U .U \x:
    id x

fn main %fn void i32 \void:
    let a %i32 wrap 9
    a
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 9);
}

#[test]
fn generics_pipe_into_generic() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/math" as *

fn id <.T> %fn .T .T \x:
    x

fn main %fn void i32 \void:
    let a %i32 5 |> id
    add a 2
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 7);
}

#[test]
fn generics_option_none_inferred_by_param() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/mem" as *

enum TestOption<.T>:
    None
    Some <.T>

fn is_none_i32 %fn TestOption i32 bool \o:
    match o:
        None:
            true
        Some v:
            false

fn main %fn void i32 \void:
    if is_none_i32 TestOption::None 1 0
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 1);
}

#[test]
fn generics_pair_inferred_by_param() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/mem" as *

struct Pair<.A,.B>:
    first <.A>
    second <.B>

fn take_ab %fn Pair i32 bool i32 \p:
    5

fn main %fn void i32 \void:
    take_ab Pair 1 true
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 5);
}

#[test]
fn generics_make_pair_wrapper() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/mem" as *
#import "core/math" as *

struct Pair<.A,.B>:
    first <.A>
    second <.B>

fn make_pair <.A,.B> %fn .A fn .B Pair .A .B \a\b:
    Pair a b

fn take_ab %fn Pair i32 bool i32 \p:
    10

fn take_ba %fn Pair bool i32 i32 \p:
    20

fn main %fn void i32 \void:
    add take_ab make_pair 1 true take_ba make_pair false 2
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 30);
}

#[test]
fn generics_make_some_wrapper() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/mem" as *
#import "core/math" as *

enum TestOption<.T>:
    None
    Some <.T>

fn make_some <.T> %fn .T TestOption .T \v:
    TestOption::Some v

fn main %fn void i32 \void:
    let a %TestOption i32 make_some 3
    let b %TestOption bool make_some true
    let x %i32 match a:
        Some v:
            v
        None:
            0
    let y %i32 match b:
        Some flag:
            if flag 1 0
        None:
            0
    add x y
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 4);
}

#[test]
fn generics_nested_option_match() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/mem" as *

enum TestOption<.T>:
    None
    Some <.T>

fn unwrap_nested <.T> %fn TestOption TestOption .T fn .T .T \oo\default:
    match oo:
        Some inner:
            match inner:
                Some v:
                    v
                None:
                    default
        None:
            default

fn main %fn void i32 \void:
    unwrap_nested TestOption::Some TestOption::Some 9 0
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 9);
}

#[test]
fn generics_enum_two_params_match_payloads() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/mem" as *

enum Either<.A,.B>:
    Left <.A>
    Right <.B>

fn pick <.A,.B> %fn .A fn .B fn bool Either .A .B \a\b\flag:
    if flag:
        Either::Left a
        else:
            Either::Right b

fn to_i32 %fn Either i32 bool i32 \e:
    match e:
        Left v:
            v
        Right b:
            if b 1 0

fn main %fn void i32 \void:
    let e %Either i32 bool pick 7 true true
    to_i32 e
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 7);
}

#[test]
fn generics_nested_apply_in_payload() {
    let src = r#"
#entry main
#indent 4
#target wasm
#import "core/mem" as *

enum TestOption<.T>:
    None
    Some <.T>

enum Wrap<.T>:
    Wrap <TestOption<.T>>

fn unwrap %fn Wrap i32 i32 \w:
    match w:
        Wrap o:
            match o:
                Some v:
                    v
                None:
                    0

fn main %fn void i32 \void:
    unwrap Wrap::Wrap TestOption::Some 12
"#;

    let v = run_main_i32(src);
    assert_eq!(v, 12);
}

#[test]
fn generics_ascription_mismatch_is_error() {
    let src = r#"
#entry main
#indent 4
#target wasm

enum TestOption<.T>:
    None
    Some <.T>

fn main %fn void i32 \void:
    let x %TestOption i32 TestOption::Some true
    0
"#;

    compile_err(src);
}

#[test]
fn generics_same_type_param_mismatch_is_error() {
    let src = r#"
#entry main
#indent 4
#target wasm

fn same <.T> %fn .T fn .T i32 \a\b:
    0

fn main %fn void i32 \void:
    same 1 true
"#;

    compile_err_has_type_code(src, TypeDiagnosticCode::GenericConstraintConflict);
}

fn shared_parameter_error(body: &str) -> (String, nepl_core::diagnostic::Diagnostic) {
    let src = format!(
        r"#entry main
#target core
#no_prelude
fn same <.T> %fn .T fn .T i32 \_\_: 0
fn triple <.T> %fn .T fn .T fn .T i32 \_\_\_: 0
fn fixed <.T> %fn bool fn .T fn .T i32 \_\_\_: 0
fn main %fn void i32 \void:
    {body}
"
    );
    let result = compile_wasm(
        FileId(0),
        &src,
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            verbose: false,
            profile: None,
            test_mode: false,
        },
    );
    let CoreError::Diagnostics(diags) = result.expect_err("expected diagnostics") else {
        panic!("expected diagnostics for {src}");
    };
    let mut errors = diags.into_iter()
        .filter(|diag| diag.severity == nepl_core::diagnostic::Severity::Error);
    let error = errors.next().unwrap_or_else(|| panic!("missing error for {src}"));
    assert!(errors.next().is_none(), "{src}\n{error:?}");
    (src, error)
}

#[test]
fn conflicting_arguments_identify_both_sources_in_prefix_and_pipe_calls() {
    for (body, first, second) in [
        ("same 1 true", ("1", "i32"), ("true", "bool")),
        ("same true 1", ("true", "bool"), ("1", "i32")),
        ("same %i64 1 true", ("1", "i64"), ("true", "bool")),
        ("same 1 %bool true", ("1", "i32"), ("true", "bool")),
        ("same true %i64 1", ("true", "bool"), ("1", "i64")),
        ("same %i64 1 %i32 2", ("1", "i64"), ("2", "i32")),
        ("same 'a' false", ("'a'", "char"), ("false", "bool")),
        ("1 |> same true", ("1", "i32"), ("true", "bool")),
        ("true |> same 1", ("true", "bool"), ("1", "i32")),
        ("true |> same %i64 1", ("true", "bool"), ("1", "i64")),
        ("let n %i64 1\n    n |> same true", ("n", "i64"), ("true", "bool")),
    ] {
        let (src, error) = shared_parameter_error(body);
        assert_eq!(error.code, DiagnosticCode::Type(TypeDiagnosticCode::GenericConstraintConflict),
            "{src}\n{error:?}");
        let call = src.rfind("same").unwrap();
        let span = error.primary.span;
        assert_eq!((span.start as usize, span.end as usize), (call, call + 4), "{src}");
        for (idx, (token, ty)) in [first, second].into_iter().enumerate() {
            let start = src.rfind(token).unwrap();
            let message = format!("argument {} requires `{}` to be `{}`", idx + 1, ".T", ty);
            assert!(error.secondary.iter().any(|label| {
                label.span.start as usize == start
                    && label.span.end as usize == start + token.len()
                    && label.message.as_deref() == Some(message.as_str())
            }), "{src}\n{error:?}");
        }
    }
}

#[test]
fn fixed_arguments_take_precedence_over_a_literal_default_in_a_conflict() {
    let (src, error) = shared_parameter_error("triple 1 %i64 2 true");
    assert_eq!(error.code, DiagnosticCode::Type(TypeDiagnosticCode::GenericConstraintConflict),
        "{src}\n{error:?}");
    assert!(error.message.contains("i64") && error.message.contains("bool"), "{error:?}");
    let labels = error.secondary.iter().map(|label| {
        &src[label.span.start as usize..label.span.end as usize]
    }).collect::<Vec<_>>();
    assert!(labels.contains(&"2") && labels.contains(&"true"), "{src}\n{error:?}");
    assert!(!labels.contains(&"1"), "{src}\n{error:?}");
}

#[test]
fn a_later_generic_conflict_preserves_an_unrelated_argument_diagnostic() {
    let (src, error) = shared_parameter_error("fixed 1 true %i64 2");
    assert_eq!(error.code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch),
        "{src}\n{error:?}");
    let span = error.primary.span;
    assert_eq!(&src[span.start as usize..span.end as usize], "1", "{src}");
}

#[test]
fn generics_enum_payload_mismatch_is_error() {
    let src = r#"
#entry main
#indent 4
#target wasm

enum Either<.A,.B>:
    Left <.A>
    Right <.B>

fn main %fn void i32 \void:
    let e %Either i32 bool Either::Left true
    0
"#;

    compile_err(src);
}

#[test]
fn generics_nested_apply_payload_mismatch_is_error() {
    let src = r#"
#entry main
#indent 4
#target wasm

enum TestOption<.T>:
    None
    Some <.T>

enum Wrap<.T>:
    Wrap <TestOption<.T>>

fn main %fn void i32 \void:
    let w %Wrap i32 Wrap::Wrap TestOption::Some true
    0
"#;

    compile_err(src);
}

#[test]
fn generics_wrong_arg_count_is_error() {
    let src = r#"
#entry main
#indent 4
#target wasm

enum TestOption<.T>:
    None
    Some <.T>

fn main %fn void i32 \void:
    let x %TestOption
    0
"#;

    let parsed = nepl_core::parser::parse_tokens(FileId(0), nepl_core::lexer::lex(FileId(0), src));
    let diagnostic = parsed.diagnostics.first().expect("missing type argument");
    assert_eq!(
        diagnostic.code,
        DiagnosticCode::Parser(nepl_core::diagnostic_codes::ParserDiagnosticCode::TypeExprInvalid)
    );
    assert!(diagnostic.message.contains("`TestOption` needs 1 type argument, found 0"));
}

#[test]
fn dotted_fields_use_the_monomorphized_layout() {
    let src = r#"
#entry main
#target core
#no_prelude

struct Wide:
    first %i32
    second %i32

struct Frame<.T>:
    data %.T
    count %i32

struct Wrapper<.T>:
    frame %Frame .T

fn count <.T> %fn Wrapper .T i32 \wrapper:
    wrapper.frame.count

fn main %fn void i32 \void:
    count Wrapper Frame Wide 7 13 42
"#;
    assert_eq!(run_main_i32(src), 42);
}

#[test]
fn projected_result_and_vector_move_independently_in_either_field_order() {
    for concrete in [false, true] {
        for first in [true, false] {
            let fields = if first {
                "    first %Result .T .E\n    second %Vec i32"
            } else {
                "    second %Vec i32\n    first %Result .T .E"
            };
            let values = if first {
                "value storage"
            } else {
                "storage value"
            };
            let mut src = format!(
                r#"
#target core
#entry main
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as {{ Vec }}
#import "core/result" as *

struct Pair<.T, .E>:
{fields}

fn make <.T, .E> %fn Result .T .E fn Vec i32 Pair .T .E \value\storage:
    Pair {values}

fn take_first <.T, .E> %impure fn Pair .T .E Result .T .E \pair:
    v::free pair.second
    pair.first

fn main %impure fn void i32 \void:
    let a %Vec i32 unwrap_ok v::new
    let b %Vec i32 unwrap_ok v::new
    let pair %Pair Vec i32 Vec i32 make Result::Ok a b
    match take_first pair:
        Result::Ok x:
            v::free x
        Result::Err y:
            v::free y
    42
"#
            );
            if concrete {
                src = src
                    .replace("<.T, .E>", "")
                    .replace("Pair .T .E", "Pair")
                    .replace("Result .T .E", "Result Vec i32 Vec i32")
                    .replace("%Pair Vec i32 Vec i32", "%Pair");
            }
            assert_eq!(run_main_i32(&src), 42, "{src}");
        }
    }
}

mod harness;

use harness::run_main_i32;
use nepl_core::diagnostic::Severity;
use nepl_core::diagnostic_codes::{DiagnosticCode, TypeDiagnosticCode};
use nepl_core::loader::Loader;
use nepl_core::{typecheck, BuildProfile, CompileTarget};
use std::path::PathBuf;

fn errors(source: &str) -> Vec<nepl_core::diagnostic::Diagnostic> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../stdlib");
    let loaded = Loader::new(root)
        .load_inline("integer_context.nepl".into(), source.into())
        .expect("load");
    typecheck::typecheck(
        &loaded.module,
        CompileTarget::Wasm,
        BuildProfile::Debug,
        Some(&loaded.source_map),
    )
    .diagnostics
    .into_iter()
    .filter(|d| d.severity == Severity::Error)
    .collect()
}

// 戻り値が同じ二定義の選択を区別する。いずれも手書きであり、
// Result を受け取る定義と整数を受け取る定義は異なる計算を行う。
fn result_source(reverse: bool, expression: &str) -> String {
    let mut definitions = [
        r"fn combine %fn i32 fn i32 i32 \_\_: -31",
        r"fn combine %fn i32 fn i32 Result i32 ArithmeticError \_\_:
    Result::Err ArithmeticError::Plain",
        r"fn combine %fn Result i32 ArithmeticError fn Result i32 ArithmeticError Result i32 ArithmeticError \a\b:
    match a:
        Result::Err e: Result::Err e
        Result::Ok x:
            match b:
                Result::Err e: Result::Err e
                Result::Ok y:
                    match checked::add x y:
                        Option::Some n: Result::Ok n
                        Option::None: Result::Err ArithmeticError::Overflow",
    ];
    if reverse {
        definitions.reverse();
    }
    format!(
        r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/math/checked" as checked
#import "core/option" as {{ Option }}
enum ArithmeticError:
    Overflow
    Plain
fn from_integer_literal %fn i32 Result i32 ArithmeticError \n:
    Result::Ok n
{}
fn main %fn void i32 \void:
    match %Result i32 ArithmeticError {expression}:
        Result::Ok value: value
        Result::Err error:
            match error:
                ArithmeticError::Overflow: -101
                ArithmeticError::Plain: -42
"#,
        definitions.join("\n")
    )
}

#[test]
fn expected_result_constrains_each_integer_and_each_application() {
    for reverse in [false, true] {
        for (expression, value) in [
            ("combine 1 2", -42),
            ("combine %Result i32 ArithmeticError 1 2", 3),
            ("combine 1 %Result i32 ArithmeticError 2", 3),
            ("combine 1 combine %Result i32 ArithmeticError 2 3", 6),
            ("combine combine %Result i32 ArithmeticError 1 2 3", 6),
            (
                "combine %Result i32 ArithmeticError 1 combine combine %Result i32 ArithmeticError 2 3 combine %Result i32 ArithmeticError 4 5",
                15,
            ),
            (
                "combine %Result i32 ArithmeticError 1 combine combine %Result i32 ArithmeticError 2147483647 1 combine %Result i32 ArithmeticError 4 5",
                -101,
            ),
            ("1 |> combine %Result i32 ArithmeticError 2 |> combine 3 |> combine 4", 10),
            ("combine %Result i32 ArithmeticError 2147483647 1 |> combine 2", -101),
        ] {
            let source = result_source(reverse, expression);
            assert_eq!(run_main_i32(&source), value, "{expression}, reverse={reverse}");
        }
    }
}

#[test]
fn shared_parameters_preserve_the_contextual_result_of_an_integer_expression() {
    let generic = r"fn keep <.T> %fn .T .T \x: x
fn choose <.T> %fn .T fn .T .T \x\_: x
fn main";
    for reverse in [false, true] {
        for (expression, expected) in [
            ("combine keep 1 2", -42),
            ("combine 1 keep 2", -42),
            ("combine keep 1 keep 2", -42),
            ("combine keep 1 %Result i32 ArithmeticError 2", 3),
            ("combine %Result i32 ArithmeticError 1 keep 2", 3),
            ("combine keep %Result i32 ArithmeticError 1 keep 2", 3),
            ("combine 1 keep combine %Result i32 ArithmeticError 2 3", 6),
            ("combine keep combine %Result i32 ArithmeticError 1 2 3", 6),
            ("combine 1 keep keep combine %Result i32 ArithmeticError 2 3", 6),
            ("combine 1 keep combine %Result i32 ArithmeticError 2147483647 1", -101),
            ("combine keep combine %Result i32 ArithmeticError 2147483647 1 3", -101),
            ("combine choose 1 2 %Result i32 ArithmeticError 3", 4),
            ("combine %Result i32 ArithmeticError 1 choose 2 3", 3),
            ("keep 1 |> combine %Result i32 ArithmeticError 2", 3),
            ("1 |> keep |> combine %Result i32 ArithmeticError 2", 3),
            ("1 |> keep |> keep |> combine %Result i32 ArithmeticError 2", 3),
            ("combine %Result i32 ArithmeticError 1 2 |> keep |> combine 3", 6),
            ("combine %Result i32 ArithmeticError 2147483647 1 |> keep |> combine 3", -101),
            ("combine keep %i32 1 2", -42),
            ("combine 1 keep %i32 2", -42),
            ("combine 1 choose 2 %i32 3", -42),
        ] {
            let source = result_source(reverse, expression).replace("fn main", generic);
            assert_eq!(run_main_i32(&source), expected, "{expression}, reverse={reverse}");
        }
    }
}

#[test]
fn a_bound_on_a_shared_type_can_require_the_plain_integer() {
    let generic = r"trait Scalar:
    fn value %fn Self i32 \_: 0
impl Scalar for i32:
    fn value %fn i32 i32 \n: n
fn identity <.T> %fn .T .T \x: x
fn keep <.T: Scalar> %fn .T .T \x: x
fn main";
    for expression in [
        "combine keep 1 2",
        "combine 1 keep 2",
        "combine keep 1 keep 2",
        "combine keep<i32> 1 2",
        "keep 1 |> combine 2",
        "1 |> keep |> combine 2",
        "combine keep combine 1 2 3",
        "combine 1 keep combine 2 3",
        "combine 1 2 |> keep |> combine 3",
        "combine 1 2 |> identity |> keep |> combine 3",
        "combine keep identity combine 1 2 3",
        "combine identity keep combine 1 2 3",
    ] {
        let source = result_source(false, expression).replace("fn main", generic);
        assert_eq!(run_main_i32(&source), -42, "{expression}");
    }
}

#[test]
fn shared_constraints_apply_before_integer_defaults() {
    let generic = r"trait Scalar:
    fn value %fn Self i32 \_: 0
impl Scalar for Result i32 ArithmeticError:
    fn value %fn Result i32 ArithmeticError i32 \_: 1
fn keep <.T: Scalar> %fn .T .T \x: x
fn main";
    let both = generic.replace(
        "fn keep",
        "impl Scalar for i32:\n    fn value %fn i32 i32 \\n: n\nfn keep",
    );
    for (declarations, default) in [(generic, 3), (both.as_str(), -42)] {
        for (expression, value) in [
            ("combine keep 1 2", default),
            ("combine 1 keep 2", default),
            ("combine 1 keep combine %Result i32 ArithmeticError 2 3", 6),
            ("combine %Result i32 ArithmeticError 1 2 |> keep |> combine 3", 6),
        ] {
            let source = result_source(false, expression).replace("fn main", declarations);
            assert_eq!(run_main_i32(&source), value, "{expression}");
        }
    }
}

#[test]
fn an_inner_producer_must_accept_the_proposed_result_before_defaulting() {
    let generic = r"fn keep <.T> %fn .T .T \x: x
fn pick %fn i32 bool \_: true
fn pick %fn i32 i32 \_: 1
fn main";
    for expression in [
        "combine keep pick 1 2",
        "combine 1 keep pick 2",
        "combine 1 keep keep pick 2",
        "pick 1 |> keep |> combine 2",
        "pick 1 |> keep |> keep |> combine 2",
    ] {
        let source = result_source(false, expression).replace("fn main", generic);
        assert_eq!(run_main_i32(&source), -42, "{expression}");
    }
}

#[test]
fn explicit_result_operands_preserve_the_width_of_each_parameter() {
    let declarations = r"fn from_integer_literal %fn i64 Result i64 ArithmeticError \n:
    Result::Ok n
fn fold %fn i64 fn i32 i32 \_\_: -31
fn fold %fn i64 fn i32 Result i32 ArithmeticError \_\_: Result::Ok -42
fn fold %fn Result i64 ArithmeticError fn Result i32 ArithmeticError Result i32 ArithmeticError \_\b:
    b
fn main";
    for (expression, expected) in [
        ("fold 2147483648 2", -42),
        ("fold 2147483648 %Result i32 ArithmeticError 2", 2),
        ("fold 1 fold 2 %Result i32 ArithmeticError 3", 3),
        ("1 |> fold %Result i32 ArithmeticError 2", 2),
        ("fold %i64 1 2", -42),
        ("fold 1 %i32 2", -42),
    ] {
        let source = result_source(false, expression).replace("fn main", declarations);
        assert_eq!(run_main_i32(&source), expected, "{expression}");
    }
}

#[test]
fn a_typed_function_value_accepts_contextual_operands() {
    let binding = r"    let f %fn Result i32 ArithmeticError fn Result i32 ArithmeticError Result i32 ArithmeticError @combine
    match %Result";
    for (expression, expected) in [
        ("f 1 combine 2 3", -42),
        ("f 1 combine %Result i32 ArithmeticError 2 3", 6),
        ("1 |> f 2 |> f 3", 6),
        ("combine f 2147483647 1 3", -101),
    ] {
        let source = result_source(false, expression).replace("    match %Result", binding);
        assert_eq!(run_main_i32(&source), expected, "{expression}");
    }
}

#[test]
fn a_fixed_integer_remains_an_integer() {
    for expression in [
        "combine fixed 2",
        "combine 1 fixed",
        "combine %i32 1 2",
        "combine 1 %i32 2",
        "combine 1 %i32 combine fixed 2",
        "combine %i32 combine 1 fixed 2",
        "combine %i32 combine fixed fixed combine 3 4",
        "combine %i32 combine 1 2 combine fixed fixed",
        "fixed |> combine 2",
        "1 |> combine fixed",
    ] {
        let source = result_source(false, expression)
            .replace("    match %Result", "    let fixed %i32 1\n    match %Result");
        assert_eq!(run_main_i32(&source), -42, "{expression}");
    }
}

#[test]
fn an_unavailable_constructor_leaves_the_integer_overload() {
    for expression in [
        "combine 1 combine 2 3",
        "combine combine 1 2 3",
        "combine 1 combine combine 2 3 combine 4 5",
        "combine %i32 combine 1 2 combine 3 4",
        "1 |> combine 2 |> combine 3",
    ] {
        let source = result_source(false, expression)
            .replace("fn from_integer_literal", "fn explicit_value");
        assert_eq!(run_main_i32(&source), -42, "{expression}");
    }
}

#[test]
fn unrelated_overloads_cannot_select_a_nested_result() {
    for (source, argument, effect, value) in [
        ("i64", "Result i32 ArithmeticError", "fn", "Result::Ok"),
        ("i32", "Result i32 bool", "fn", "Result::Ok"),
        ("i32", "Other i32 ArithmeticError", "fn", "Other::Value"),
        ("i32", "Result i32 ArithmeticError", "impure fn", "Result::Ok"),
    ] {
        let functions = format!(
            r"enum Other<.A, .B>:
    Value %.A
    Error %.B
fn read %fn i32 {source} \_: 1
fn read %fn i32 {argument} \x: {value} x
fn take %fn {source} Result i32 ArithmeticError \_: Result::Ok 1
fn take %{effect} {argument} Result i32 ArithmeticError \_: Result::Ok 2
fn main"
        );
        for (expression, forced_expression) in [
            ("take read 1", "take %Result i32 ArithmeticError read 1"),
            ("read 1 |> take", "1 |> %Result i32 ArithmeticError read |> take"),
        ] {
            let program = result_source(false, expression).replace("fn main", &functions);
            let program = if effect == "impure fn" {
                assert_eq!(run_main_i32(&program), 1, "{program}");
                let forced = program.replace(expression, forced_expression);
                let diagnostics = errors(&forced);
                assert_eq!(diagnostics.len(), 1, "{forced} {diagnostics:?}");
                let d = &diagnostics[0];
                assert_eq!(d.code.as_str(), "effect.pure.calls_impure", "{forced}");
                let span = d.primary.span;
                assert_eq!(&forced[span.start as usize..span.end as usize], "take");
                let permitted = forced.replace("fn main %fn", "fn main %impure fn");
                assert_eq!(run_main_i32(&permitted), 2, "{permitted}");
                program.replace("fn main %fn", "fn main %impure fn")
            } else {
                program
            };
            let diagnostics = errors(&program);
            assert_eq!(diagnostics.len(), 1, "{program} {diagnostics:?}");
            let d = &diagnostics[0];
            assert_eq!(
                d.code,
                DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)
            );
            let span = d.primary.span;
            assert_eq!(&program[span.start as usize..span.end as usize], "read");
        }
    }
}

#[test]
fn only_representable_literals_select_a_constructor() {
    for (expression, expected) in [
        ("combine 255 0", -42),
        ("combine %Result i32 ArithmeticError 255 0", 2),
        ("combine 256 0", -42),
        ("combine -1 0", -42),
        ("combine 256 combine 1 2", -42),
        ("combine combine 1 2 256", -42),
        ("combine 1 %i32 combine 256 0", -42),
        ("combine %i32 combine 256 0 1", -42),
        ("1 |> combine 2 |> combine 256", -42),
    ] {
        let source = result_source(false, expression).replace(
            r"fn from_integer_literal %fn i32 Result i32 ArithmeticError \n:
    Result::Ok n",
            r"fn from_integer_literal %fn u8 Result i32 ArithmeticError \_:
    Result::Ok 1",
        );
        assert_eq!(run_main_i32(&source), expected, "{expression}");
    }
}

#[test]
fn a_shared_return_type_does_not_select_a_handwritten_overload() {
    for (types, ty, constructor) in [
        (
            r"struct Envelope<.T>:
    value %.T
fn from_integer_literal %fn i32 Envelope i32 \x: Envelope x",
            "Envelope i32",
            "Envelope",
        ),
        (
            r#"#import "core/math/saturating/value" as *"#,
            "Saturating i32",
            "Saturating",
        ),
    ] {
        let direct = format!(r"fn select %fn i32 {ty} \_: {constructor} 31");
        let wrapped = format!(r"fn select %fn {ty} {ty} \_: {constructor} 47");
        for decls in [[&direct, &wrapped], [&wrapped, &direct]] {
            for (expr, expected) in [
                ("select 1".to_owned(), 31),
                (format!("%{ty} select 1"), 31),
                (format!("%{ty} 1 |> select"), 31),
                (format!("%{ty} select %i32 1"), 31),
                (format!("%{ty} select %{ty} 1"), 47),
            ] {
                let source = format!(
                    r"#entry main
#target core
#no_prelude
{types}
{}
{}
fn main %fn void i32 \void:
    let result {expr}
    result.value
",
                    decls[0], decls[1]
                );
                assert_eq!(run_main_i32(&source), expected, "{source}");
            }
        }
    }
}

#[test]
fn an_integer_input_does_not_determine_a_producers_return_type() {
    let direct = r"fn select %fn i32 Envelope i32 \_: Envelope 31";
    let wrapped = r"fn select %fn Envelope i32 Envelope i32 \_: Envelope 47";
    for decls in [[direct, wrapped], [wrapped, direct]] {
        for (ty, arg) in [("i32", "1"), ("bool", "true")] {
            let source = |expr: &str| format!(
                r"#entry main
#target core
#no_prelude
struct Envelope<.T>:
    value %.T
fn read %fn {ty} i32 \_: 1
fn read %fn {ty} Envelope i32 \_: Envelope 1
{}
fn main %fn void i32 \void:
    let fixed %{ty} {arg}
    let result %Envelope i32 {expr}
    result.value
",
                decls.join("\n")
            );
            for expr in ["select read fixed", "read fixed |> select"] {
                let src = source(expr);
                let diagnostics = errors(&src);
                assert_eq!(diagnostics.len(), 1, "{src}\n{diagnostics:?}");
                let d = &diagnostics[0];
                assert_eq!(d.code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous));
                let span = d.primary.span;
                assert_eq!(&src[span.start as usize..span.end as usize], "read");
            }
            assert_eq!(run_main_i32(&source("select %i32 read fixed")), 31);
            assert_eq!(run_main_i32(&source("select %Envelope i32 read fixed")), 47);
        }
    }
}

fn saturation(body: &str) -> String {
    format!(
        r#"#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/math/saturating/value" as *
fn main %fn void i32 \void:
    {body}
"#
    )
}

#[test]
fn saturation_preserves_the_contextual_width_and_the_default_integer() {
    let source = saturation(
        "let ordinary add 2147483647 1
    let narrow %Saturating i32 sub add 2147483647 1 1
    let wide %Saturating i64 9223372036854775807 |> add 1 |> sub 1
    if eq ordinary -2147483648 if eq wide.value 9223372036854775806 narrow.value 0 0",
    );
    assert_eq!(run_main_i32(&source), 2147483646);
}

#[test]
fn unannotated_literals_use_a_width_that_fits_every_operand() {
    for expression in ["add 2147483648 1", "add 1 2147483648"] {
        let source = saturation(&format!("let n {expression}\n    if eq n 2147483649 1 0"));
        assert_eq!(run_main_i32(&source), 1, "{expression}");
    }
}

fn generic_source(expression: &str, result: &str) -> String {
    let declarations = r"fn choose <.T> %fn .T fn .T .T \a\_: a
fn keep <.T> %fn .T .T \x: x
fn read %fn i32 i32 \_: 32
fn read %fn i32 i64 \_: 64
fn read %fn i32 bool \_: true
fn main";
    saturation(&format!(
        "let wide %i64 3\n    let n {expression}\n    {result}"
    ))
    .replace("fn main", declarations)
}

fn generic_selection(expression: &str, result: &str) -> i32 {
    run_main_i32(&generic_source(expression, result))
}

#[test]
fn shared_type_parameters_use_all_integer_ranges_before_defaulting() {
    for (expression, value) in [
        ("choose 2147483648 1", 2147483648_i64),
        ("choose 1 2147483648", 1),
        ("choose 2147483648 keep 1", 2147483648),
        ("choose keep 2147483648 1", 2147483648),
        ("2147483648 |> choose 1", 2147483648),
        ("2147483648 |> keep |> choose 1", 2147483648),
        ("1 |> choose 2147483648 |> choose 2", 1),
        ("1 |> choose 2 |> choose 2147483648", 1),
        ("choose keep wide 1", 3),
        ("choose 1 wide", 1),
        ("choose 1 wide |> choose 2", 1),
        ("choose keep keep wide 1", 3),
    ] {
        let result = format!("if eq n %i64 {value} 1 0");
        assert_eq!(generic_selection(expression, &result), 1, "{expression}");
    }
}

#[test]
fn a_later_integer_constrains_an_overloaded_result_only_if_its_type_is_open() {
    for expr in ["choose read 7 8", "read 7 |> choose 8", "choose read 7 keep 8"] {
        assert_eq!(generic_selection(expr, "n"), 32, "{expr}");
    }
    for expr in [
        "choose read 7 2147483648",
        "choose read 7 wide",
        "%i64 choose read 7 keep 1",
    ] {
        assert_eq!(generic_selection(expr, "if eq n %i64 64 1 0"), 1, "{expr}");
    }
    assert_eq!(generic_selection("%Saturating i32 choose 1 keep 2", "n.value"), 1);
}

#[test]
fn a_fixed_shared_type_reports_the_literal_out_of_range_in_either_position() {
    for (expression, literal) in [
        ("choose 300 %u8 1", "300"),
        ("choose %u8 1 300", "300"),
        ("choose 2147483648 %i32 1", "2147483648"),
        ("choose %i32 1 2147483648", "2147483648"),
        ("%u8 256 |> choose 1", "256"),
        ("%u8 1 |> choose 256", "256"),
    ] {
        let source = generic_source(expression, "0");
        let diagnostics = errors(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
        let d = &diagnostics[0];
        assert_eq!(d.code, DiagnosticCode::Type(TypeDiagnosticCode::LiteralIntInvalid));
        let span = d.primary.span;
        assert_eq!(&source[span.start as usize..span.end as usize], literal);
    }
}

#[test]
fn literal_construction_requires_a_visible_signature() {
    let source = saturation("let n %Saturating i32 1\n    n.value")
        .replace("saturating/value\" as *", "saturating/value\" as { Saturating }");
    let diagnostics = errors(&source);
    assert!(
        diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::AnnotationMismatch)),
        "{diagnostics:?}"
    );
}

#[test]
fn pure_call_constraints_precede_integer_defaults_in_both_orders() {
    for reverse in [false, true] {
        let source = |input: &str, expression: &str, impure: bool| {
            let mut declarations = [
                r"fn select %impure fn i32 i32 \_: 32".to_owned(),
                format!(r"fn select %fn {input} i32 \_: 64"),
            ];
            if reverse {
                declarations.reverse();
            }
            let effect = if impure { "impure " } else { "" };
            format!(
                r"#entry main
#target core
#no_prelude
{}
fn main %{effect}fn void i32 \void:
    {expression}
",
                declarations.join("\n")
            )
        };
        for expression in ["select 1", "1 |> select", "%i32 select 1", "select %i64 1"] {
            let src = source("i64", expression, false);
            assert_eq!(run_main_i32(&src), 64, "{src}");
        }
        assert_eq!(run_main_i32(&source("u8", "select 255", false)), 64);
        assert_eq!(run_main_i32(&source("i64", "select 1", true)), 32);
        assert_eq!(run_main_i32(&source("i64", "select %i64 1", true)), 64);
        for (input, expression) in [
            ("i64", "select %i32 1"),
            ("i64", "let n %i32 1\n    select n"),
            ("u8", "select 256"),
        ] {
            let src = source(input, expression, false);
            let diagnostics = errors(&src);
            assert_eq!(diagnostics.len(), 1, "{src}\n{diagnostics:?}");
            let d = &diagnostics[0];
            assert_eq!(d.code.as_str(), "effect.pure.calls_impure", "{src}");
            let span = d.primary.span;
            assert_eq!(&src[span.start as usize..span.end as usize], "select");
        }
    }
}

#[test]
fn an_integer_default_cannot_hide_a_pure_chain_of_calls() {
    let mut declarations = [
        r"fn select %impure fn i32 i32 \_: 32",
        r"fn select %fn i64 i32 \_: 64",
        r"fn read %fn i32 i32 \n: n",
        r"fn read %fn i64 i64 \n: n",
    ];
    for _ in 0..2 {
        let source = |body: &str| format!(
            r"#entry main
#target core
#no_prelude
{}
fn keep <.T> %fn .T .T \x: x
fn main %fn void i32 \void:
    {body}
",
            declarations.join("\n")
        );
        for expression in [
            "select read 1",
            "select read read 1",
            "select if true 1 2",
            "select keep 1",
            "select keep read 1",
            "read 1 |> select",
            "read 1 |> read |> select",
            "read 1 |> keep |> select",
            "select %i64 read 1",
            "select read %i64 1",
        ] {
            let src = source(expression);
            assert_eq!(run_main_i32(&src), 64, "{src}");
        }
        for expression in [
            "select %i32 read 1",
            "select read %i32 1",
            "select read 'x'",
            "read 'x' |> select",
            "select read read %i32 1",
            "read %i32 1 |> select",
            "let n %i32 1\n    select read n",
        ] {
            let src = source(expression);
            let diagnostics = errors(&src);
            assert_eq!(diagnostics.len(), 1, "{src}\n{diagnostics:?}");
            let d = &diagnostics[0];
            assert_eq!(d.code.as_str(), "effect.pure.calls_impure", "{src}");
            let span = d.primary.span;
            assert_eq!(&src[span.start as usize..span.end as usize], "select");
        }
        for expression in ["select read 1", "read 1 |> select", "select if true 1 2"] {
            let src = source(expression).replace("fn main %fn", "fn main %impure fn");
            assert_eq!(run_main_i32(&src), 32, "{src}");
        }
        declarations.reverse();
    }
}

#[test]
fn a_shared_literal_at_the_end_of_a_call_preserves_trait_constraints() {
    let source = |width: &str, expression: &str| format!(
        r"#entry main
#target core
#no_prelude
trait Scalar:
    fn value %fn Self i32 \_: 0
impl Scalar for {width}:
    fn value %fn {width} i32 \_: 1
fn select %impure fn i32 i32 \_: 32
fn select %fn i64 i32 \_: 64
fn keep <.T: Scalar> %fn .T .T \x: x
fn main %fn void i32 \void:
    {expression}
"
    );
    for expression in [
        "select keep 1",
        "select keep keep 1",
        "keep 1 |> select",
        "1 |> keep |> select",
        "keep keep 1 |> select",
        "1 |> keep |> keep |> select",
    ] {
        let wide = source("i64", expression);
        assert_eq!(run_main_i32(&wide), 64, "{wide}");
        let narrow = source("i32", expression);
        let diagnostics = errors(&narrow);
        assert_eq!(diagnostics.len(), 1, "{narrow}\n{diagnostics:?}");
        let d = &diagnostics[0];
        assert_eq!(d.code.as_str(), "effect.pure.calls_impure", "{narrow}");
        let span = d.primary.span;
        assert_eq!(&narrow[span.start as usize..span.end as usize], "select");
    }
}

#[test]
fn a_producer_must_satisfy_its_bound_before_a_pure_path_is_selected() {
    let mut declarations = [
        r"fn read %fn i32 i32 \n: n",
        r"fn read <.T: Scalar> %fn .T i64 \_: 7",
    ];
    for _ in 0..2 {
        let source = |ty: &str, expression: &str| format!(
            r"#entry main
#target core
#no_prelude
trait Scalar:
    fn value %fn Self i32 \_: 0
impl Scalar for {ty}:
    fn value %fn {ty} i32 \_: 1
fn select %impure fn i32 i32 \_: 32
fn select %fn i64 i32 \_: 64
{}
fn main %fn void i32 \void:
    {expression}
",
            declarations.join("\n")
        );
        for expression in ["select read 1", "read 1 |> select", "select read %i32 1"] {
            let valid = source("i32", expression);
            assert_eq!(run_main_i32(&valid), 64, "{valid}");
        }
        for expression in [
            "select read 1", "read 1 |> select", "select read %i32 1",
            "select read 'x'", "read 'x' |> select",
        ] {
            let rejected = source("bool", expression);
            let diagnostics = errors(&rejected);
            assert_eq!(diagnostics.len(), 1, "{rejected}\n{diagnostics:?}");
            let d = &diagnostics[0];
            assert_eq!(d.code.as_str(), "effect.pure.calls_impure", "{rejected}");
            let span = d.primary.span;
            assert_eq!(&rejected[span.start as usize..span.end as usize], "select");
        }
        declarations.reverse();
    }
}

#[test]
fn all_arguments_constrain_a_shared_integer_type_for_each_candidate() {
    let mut declarations = [
        r"fn read %fn i32 fn i64 i32 \n\_: n",
        r"fn read <.T: Scalar> %fn .T fn .T i64 \_\_: 7",
    ];
    for _ in 0..2 {
        let source = |expression: &str| format!(
            r"#entry main
#target core
#no_prelude
trait Scalar:
    fn value %fn Self i32 \_: 0
impl Scalar for i64:
    fn value %fn i64 i32 \_: 1
fn select %impure fn i32 i32 \_: 32
fn select %fn i64 i32 \_: 64
{}
fn main %fn void i32 \void:
    {expression}
",
            declarations.join("\n")
        );
        for inner in [
            "read 1 2147483648", "read 2147483648 1",
            "read 1 %i64 2", "read %i64 1 2",
        ] {
            for expression in [format!("select {inner}"), format!("{inner} |> select")] {
                let src = source(&expression);
                assert_eq!(run_main_i32(&src), 64, "{src}");
            }
        }
        for expression in ["select read %i32 1 2147483648", "read %i32 1 2147483648 |> select"] {
            let src = source(expression);
            let diagnostics = errors(&src);
            assert_eq!(diagnostics.len(), 1, "{src}\n{diagnostics:?}");
            let d = &diagnostics[0];
            assert_eq!(d.code.as_str(), "effect.pure.calls_impure", "{src}");
            let span = d.primary.span;
            assert_eq!(&src[span.start as usize..span.end as usize], "select");
        }
        declarations.reverse();
    }
}

#[test]
fn constructor_diagnostics_cover_the_full_visible_range_in_both_orders() {
    let mut constructors = [
        r"fn from_integer_literal %fn u8 Narrow \_: Narrow 8",
        r"fn from_integer_literal %fn i32 Narrow \_: Narrow 32",
    ];
    for _ in 0..2 {
        let source = |literal: &str| {
            format!(
                r"#entry main
#target core
#no_prelude
struct Narrow:
    value %i32
{}
fn main %fn void i32 \void:
    let result %Narrow {literal}
    result.value
",
                constructors.join("\n")
            )
        };
        for literal in ["-2147483649", "2147483648"] {
            let src = source(literal);
            let diagnostics = errors(&src);
            assert_eq!(diagnostics.len(), 1, "{src}\n{diagnostics:?}");
            let d = &diagnostics[0];
            assert_eq!(d.code, DiagnosticCode::Type(TypeDiagnosticCode::LiteralIntInvalid));
            let span = d.primary.span;
            assert_eq!(&src[span.start as usize..span.end as usize], literal);
            assert!(d.message.contains("i32"), "{d:?}");
            assert_eq!(d.helps, ["use an integer from -2147483648 through 2147483647"]);
            assert!(d.notes.iter().any(|note| note.contains("Narrow")), "{d:?}");
        }
        for literal in ["-2147483648", "255", "256", "2147483647"] {
            assert_eq!(run_main_i32(&source(literal)), 32, "{literal}");
        }
        constructors.reverse();
    }
}

#[test]
fn a_constructor_cannot_truncate_an_out_of_range_literal() {
    let source = saturation("let n %Saturating i32 2147483648\n    n.value");
    let diagnostics = errors(&source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let d = &diagnostics[0];
    assert_eq!(
        d.code,
        DiagnosticCode::Type(TypeDiagnosticCode::LiteralIntInvalid)
    );
    assert_eq!(
        d.primary.span.start as usize,
        source.find("2147483648").unwrap()
    );
}

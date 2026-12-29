use super::*;

const PACKED: &str = r"enum Packed<.T, .E>:
    Value %.T

fn unpack <.T, .E> %fn Packed .T .E .T \p:
    match p:
        Packed::Value x: x

fn source %fn void Packed i32 bool \void: Packed::Value 23
fn source %fn void Packed bool i32 \void: Packed::Value false
";

fn pipeline_source(decls: &str, expression: &str, result: &str) -> String {
    format!("#entry main\n#target core\n#no_prelude\n{PACKED}\n{decls}\nfn main %fn void i32 \\void:\n    let x {expression}\n    {result}\n")
}

#[test]
fn pipe_chain_projects_the_known_part_of_each_result_to_its_input() {
    let first = r"fn pack %fn i32 Packed i32 i32 \v: Packed::Value v";
    let second = r"fn pack %fn bool Packed bool bool \v: Packed::Value v";
    for defs in [format!("{first}\n{second}"), format!("{second}\n{first}")] {
        for (expr, result, expected) in [
            ("%i32 source |> unpack |> pack |> unpack", "x", 23),
            ("%bool source |> unpack |> pack |> unpack", "if x 7 9", 9),
            (
                "%i32:\n        source\n        |> unpack\n        |> pack\n        |> unpack",
                "x",
                23,
            ),
            ("%i32 unpack pack unpack source", "x", 23),
        ] {
            assert_eq!(
                run_main_i32(&pipeline_source(&defs, expr, result)),
                expected,
                "{expr}"
            );
        }
    }
}

#[test]
fn unannotated_bindings_propagate_the_consumers_parameter_through_generic_calls() {
    let int = r"fn parse %fn str i32 \_: 17";
    let flag = r"fn parse %fn str bool \_: false";
    for (first, second) in [(int, flag), (flag, int)] {
        let defs = format!(r"{first}
{second}
fn keep <.T> %fn .T .T \x: x
fn show %fn i32 bool \_: true
fn check %fn bool bool \x: x");
        for (expr, expected) in [
            (r#"show keep parse "a""#, 42),
            (r#"keep parse "a" |> show"#, 42),
            (r#"show keep keep parse "a""#, 42),
            (r#"keep keep parse "a" |> show"#, 42),
            (r#"parse "a" |> keep |> show"#, 42),
            (r#"check keep parse "a""#, 0),
            (r#"keep parse "a" |> check"#, 0),
        ] {
            let src = pipeline_source(&defs, expr, "if x 42 0");
            typecheck_src_with_target(&src, CompileTarget::Llvm);
            assert_eq!(run_main_i32(&src), expected, "{expr}");
        }
    }
}

#[test]
fn overloads_are_matched_across_generic_calls_in_either_order() {
    let int = r"fn parse %fn str i32 \_: 17";
    let flag = r"fn parse %fn str bool \_: true";
    let integer = r"fn show %fn i32 i32 \n: n";
    let string = r"fn show %fn str i32 \_: 8";
    for decls in [[int, flag, integer, string], [flag, int, string, integer]] {
        let defs = format!(r"{}
fn keep <.T> %fn .T .T \x: x
fn choose <.T> %fn .T fn .T .T \x\_: x", decls.join("\n"));
        for expr in [
            r#"show keep parse "a""#,
            r#"keep parse "a" |> show"#,
            r#"parse "a" |> keep |> show"#,
            r#""a" |> parse |> keep |> show"#,
            r#"show choose parse "a" 'A'"#,
            r#"choose parse "a" 'A' |> show"#,
            r#"parse "a" |> choose 'A' |> show"#,
            r#""a" |> parse |> choose 'A' |> show"#,
            r#"show keep keep parse "a""#,
            r#"parse "a" |> keep |> keep |> show"#,
        ] {
            let src = pipeline_source(&defs, expr, "x");
            typecheck_src_with_target(&src, CompileTarget::Llvm);
            assert_eq!(run_main_i32(&src), 17, "{expr}");
        }
    }
}

#[test]
fn alternative_parameters_are_projected_through_a_constructed_result() {
    let defs = r"fn parse %fn str i32 \_: 17
fn parse %fn str bool \_: false
fn wrap <.T> %fn .T Packed .T bool \x: Packed::Value x
fn show %fn Packed i32 bool i32 \p: unpack p
fn show %fn Packed str bool i32 \_: 8";
    for expr in [
        r#"show wrap parse "a""#,
        r#"wrap parse "a" |> show"#,
        r#"parse "a" |> wrap |> show"#,
        r#""a" |> parse |> wrap |> show"#,
    ] {
        let src = pipeline_source(defs, expr, "x");
        assert_eq!(run_main_i32(&src), 17, "{expr}");
    }
}

#[test]
fn matching_both_producers_through_a_generic_call_preserves_the_ambiguity() {
    let defs = r"fn parse %fn str i32 \_: 17
fn parse %fn str bool \_: false
fn keep <.T> %fn .T .T \x: x
fn show %fn i32 i32 \n: n
fn show %fn bool i32 \_: 8";
    for expr in [
        r#"show keep parse "a""#,
        r#"keep parse "a" |> show"#,
        r#"parse "a" |> keep |> show"#,
        r#""a" |> parse |> keep |> show"#,
    ] {
        let src = pipeline_source(defs, expr, "0");
        let errors = diagnostics_for_src_with_target(&src, CompileTarget::Wasm)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{expr}: {errors:?}");
        assert_eq!(errors[0].code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous));
        let span = errors[0].primary.span;
        assert_eq!(&src[span.start as usize..span.end as usize], "parse");
    }
}

#[test]
fn a_generic_consumer_without_an_input_constraint_keeps_the_inner_ambiguity() {
    let defs = r"fn parse %fn str i32 \_: 17
fn parse %fn str bool \_: false
fn keep <.T> %fn .T .T \x: x
fn ignore <.T> %fn .T bool \_: true";
    for expr in [r#"ignore keep parse "a""#, r#"keep parse "a" |> ignore"#] {
        let src = pipeline_source(defs, expr, "if x 42 0");
        let errors = diagnostics_for_src_with_target(&src, CompileTarget::Wasm)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{expr}: {errors:?}");
        assert_eq!(errors[0].code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous));
        let span = errors[0].primary.span;
        assert_eq!(&src[span.start as usize..span.end as usize], "parse");
    }
}

#[test]
fn pipe_chain_with_unknown_result_keeps_both_candidates() {
    let src = pipeline_source(
        r"fn pack <.T> %fn .T Packed .T bool \x: Packed::Value x",
        "source |> unpack |> pack |> unpack",
        "0",
    );
    let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
    assert!(
        ds.iter()
            .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)),
        "{ds:?}"
    );
}

#[test]
fn a_pipe_result_independent_of_the_input_does_not_constrain_the_source() {
    let src = pipeline_source(
        r"fn ignore <.T> %fn .T i32 \_: 0",
        "%i32 source |> unpack |> ignore",
        "x",
    );
    let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
    assert!(
        ds.iter()
            .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)),
        "{ds:?}"
    );
}

#[test]
fn an_unrelated_same_shape_result_cannot_select_a_producer() {
    for expr in [
        "%Packed i32 bool source |> discard",
        "%Packed i32 bool discard source",
    ] {
        let src = pipeline_source(
            r"fn discard <.T, .E> %fn Packed .T .E Packed i32 bool \_: Packed::Value 7",
            expr,
            "unpack x",
        );
        let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
        assert!(
            ds.iter()
                .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)),
            "{expr}: {ds:?}"
        );
    }
}

#[test]
fn later_arguments_constrain_the_first_parameter_of_a_generic_pipe_target() {
    let src = pipeline_source(
        r"fn keep <.T> %fn .T fn .T .T \v\_: v",
        "source |> unpack |> keep 1",
        "x",
    );
    assert_eq!(run_main_i32(&src), 23);
}

#[test]
fn pipe_chain_resolves_qualified_collection_overloads_from_the_block_result() {
    let src = r#"#entry main
#target std
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *

fn main %impure fn void i32 \void:
    let xs %Vec i32:
        v::new
        |> unwrap_ok
        |> v::push 1
        |> unwrap_ok
    let n v::len &xs
    v::free xs;
    n
"#;
    typecheck_src_with_target(src, CompileTarget::Wasi);
}

#[test]
fn pipe_chain_selects_the_collection_before_checking_element_bounds() {
    let src = r#"#entry main
#target std
#import "alloc/collections/vec" as *
#import "alloc/collections/stack" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let xs %Stack i32:
        new
        |> unwrap_ok
        |> push 10
        |> unwrap_ok
    let n len &xs
    free xs;
    n
"#;
    typecheck_src_with_target(src, CompileTarget::Wasi);
}

const MIXED: [&str; 2] = [
    r"fn select %fn bool fn i32 i32 \flag\x: if flag x 0",
    r"fn select %fn i32 fn i32 fn i32 fn i32 i32 \x\y\start\end: end",
];

fn mixed_source(declarations: &str, expression: &str) -> String {
    format!(
        r#"#entry main
#target core
#no_prelude
{declarations}
fn step %fn i32 fn i32 i32 \a\b: a
fn step %fn bool fn bool bool \a\b: a
fn third %fn i32 fn i32 fn i32 i32 \a\b\c: c
fn main %fn void i32 \void:
    {expression}
"#
    )
}

#[test]
fn argument_count_is_rechecked_after_nested_prefix_calls() {
    for order in [[0, 1], [1, 0]] {
        let decls = order.map(|i| MIXED[i]).join("\n");
        for (expr, expected) in [
            ("select 1 2 step 3 4 5", 5),
            ("1 |> select 2 step 3 4 5", 5),
            ("1 |> select 2 step 3 4 5 |> step 6", 5),
            ("1 |> select 2 step step 3 4 4 5", 5),
            ("select 1 2 step 3 4 step 5 6", 5),
            ("select true 8", 8),
            ("true |> select 8 |> step 0", 8),
            ("third select true 8 9 10", 10),
            ("third select true step 8 7 9 10", 10),
            ("let mut v 1\n    set v v |> select 2 step 3 4 5\n    v", 5),
        ] {
            let source = mixed_source(&decls, expr);
            assert_eq!(run_main_i32(&source), expected, "{source}");
        }
    }
}

const CHOOSE_SHORT: &str = r"fn choose <.T> %fn bool fn .T .T \_flag\x: x";
const CHOOSE_LONG: &str = r"fn choose <.T> %fn i32 fn .T fn .T .T \_n\_x\y: y";
const SHOW: &str = r"fn show %fn i32 i32 \x: x
fn show %fn bool i32 \x: if x 1 2";

#[test]
fn pipe_reduces_the_shorter_overload_after_argument_projection() {
    let callbacks = r"fn keep %fn i32 i32 \x: x
fn apply %fn i32 fn fn i32 i32 i32 \x\f: f x
fn apply %fn bool fn fn i32 i32 i32 \_x\f: f 0";
    for pair in [[CHOOSE_SHORT, CHOOSE_LONG], [CHOOSE_LONG, CHOOSE_SHORT]] {
        let defs = [pair[0], pair[1], SHOW, callbacks].join("\n");
        for (expr, expected) in [
            ("show choose true 42", 42),
            ("choose true 42 |> show", 42),
            ("true |> choose 42 |> show", 42),
            ("%i32 choose true 42 |> show", 42),
            ("choose true %i32 42 |> show", 42),
            ("true |> choose<i32> 42 |> show", 42),
            ("choose<bool> true false |> show", 2),
            ("choose true 42 |> apply @keep", 42),
            ("choose true 42 |> apply \\x:\n        x", 42),
            ("1 |> choose<i32> 41 42 |> show", 42),
        ] {
            let source = mixed_source(&defs, expr);
            assert_eq!(run_main_i32(&source), expected, "{source}");
        }
    }
}

#[test]
fn pipe_uses_the_selected_result_and_effect() {
    let pure = [
        r"fn choose %fn bool bool \x: x",
        r"fn choose %impure fn i32 impure fn i32 i32 \_x\y: y",
        SHOW,
    ]
    .join("\n");
    let impure = [
        r"fn choose %impure fn bool bool \x: x",
        r"fn choose %fn i32 fn i32 i32 \_x\y: y",
        SHOW,
    ]
    .join("\n");
    let expr = "false |> choose |> show";
    assert_eq!(run_main_i32(&mixed_source(&pure, expr)), 2);
    let source = mixed_source(&impure, expr);
    let diagnostics = diagnostics_for_src_with_target(&source, CompileTarget::Wasm);
    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.as_str())
        .collect::<Vec<_>>();
    assert_eq!(errors, ["effect.pure.calls_impure"], "{diagnostics:#?}");
    let source = source.replace("fn main %fn", "fn main %impure fn");
    assert_eq!(run_main_i32(&source), 2);
}

#[test]
fn pipe_preserves_short_overload_errors_and_argument_spans() {
    let generic = [CHOOSE_SHORT, CHOOSE_LONG, SHOW].join("\n");
    let ambiguous = [
        r"fn choose %fn bool i32 \_: 42",
        r"fn choose %fn bool bool \x: x",
        r"fn choose %fn i32 fn bool i32 \x\_: x",
        SHOW,
    ]
    .join("\n");
    for (defs, expr, code, marked) in [
        (&generic, "choose 42 true |> show", "type.overload.no_match", "42"),
        (&generic, "true |> choose<i32> false |> show", "type.overload.no_match", "false"),
        (&ambiguous, "true |> choose |> show", "type.overload.ambiguous", "choose"),
    ] {
        let source = mixed_source(defs, expr);
        let diagnostics = diagnostics_for_src_with_target(&source, CompileTarget::Wasm);
        let errors = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| {
                let span = d.primary.span;
                (d.code.as_str(), &source[span.start as usize..span.end as usize])
            })
            .collect::<Vec<_>>();
        assert_eq!(errors, [(code, marked)], "{source}\n{diagnostics:#?}");
    }
}

#[test]
fn matching_argument_prefixes_conflict_in_either_declaration_order() {
    let generic = r"fn select <.T> %fn .T fn i32 i32 \a\b: b";
    for pair in [[generic, MIXED[1]], [MIXED[1], generic]] {
        let source = mixed_source(&pair.join("\n"), "0");
        let diagnostics = diagnostics_for_src_with_target(&source, CompileTarget::Wasm);
        let errors: Vec<_> = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code.as_str())
            .collect();
        assert_eq!(errors, ["type.overload.ambiguous"], "{diagnostics:?}");
    }
}

fn assert_literal_prefix_conflict(types: &str, short: &str, long: &str) {
    for pair in [[short, long], [long, short]] {
        let declarations = format!("{types}\n{}\n{}", pair[0], pair[1]);
        let source = mixed_source(&declarations, "0");
        let diagnostics = diagnostics_for_src_with_target(&source, CompileTarget::Wasm);
        let errors: Vec<_> = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "{source}\n{diagnostics:?}");
        let d = errors[0];
        assert_eq!(
            d.code,
            DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)
        );
        assert_eq!(d.secondary.len(), 1, "{d:?}");
        let first = source.find("select").unwrap();
        let second = source.rfind("select").unwrap();
        for (label, offset) in [(&d.secondary[0], first), (&d.primary, second)] {
            let span = label.span;
            assert_eq!((span.start as usize, span.end as usize), (offset, offset + 6));
        }
    }
}

#[test]
fn character_literals_can_make_distinct_parameter_types_overlap() {
    for (a, b) in [("char", "i32"), ("u8", "char"), ("i32", "u8")] {
        let short = format!(r"fn select %fn {a} i32 \a: 1");
        let long = format!(r"fn select %fn {b} fn i32 i32 \a\b: b");
        assert_literal_prefix_conflict("", &short, &long);
    }
}

#[test]
fn integer_literals_can_make_distinct_parameter_types_overlap() {
    for (a, b) in [("i32", "i64"), ("i64", "i32"), ("u8", "i64"), ("i64", "u8")] {
        let short = format!(r"fn select %fn {a} i32 \_: 1");
        let long = format!(r"fn select %fn {b} fn i32 i32 \_\b: b");
        assert_literal_prefix_conflict("", &short, &long);
    }
    assert_literal_prefix_conflict(
        "struct Pack<.T>:\n    x %.T",
        r"fn select <.T> %fn .T fn Pack .T i32 \_\_: 32",
        r"fn select %fn i64 fn Pack i32 fn i32 i32 \_\_\_: 64",
    );
    assert_literal_prefix_conflict(
        "",
        r"fn select <.T> %fn .T fn .T i32 \_\_: 32",
        r"fn select %fn char fn i64 fn i32 i32 \_\_\_: 64",
    );
}

#[test]
fn distinct_literal_kinds_or_other_arguments_identify_the_end_of_a_call() {
    let short = r"fn select %fn char i32 \_: 1";
    let long = r"fn select %fn i64 fn i32 i32 \_\b: b";
    for pair in [[short, long], [long, short]] {
        for (expr, expected) in [
            ("select 'a'", 1),
            ("'a' |> select", 1),
            ("select 1 9", 9),
            ("1 |> select 9", 9),
        ] {
            let src = mixed_source(&pair.join("\n"), expr);
            assert_eq!(run_main_i32(&src), expected, "{src}");
        }
    }
    let short = r"fn select %fn i32 fn bool i32 \_\_: 1";
    let long = r"fn select %fn i64 fn i32 fn i32 i32 \_\_\c: c";
    for pair in [[short, long], [long, short]] {
        for (expr, expected) in [("third select 1 true 3 4", 4), ("1 |> select 2 5", 5)] {
            let src = mixed_source(&pair.join("\n"), expr);
            assert_eq!(run_main_i32(&src), expected, "{src}");
        }
    }
    let short = r"fn select <.T> %fn .T fn Pack .T i32 \_\_: 32";
    let long = r"fn select %fn i64 fn Pack char fn i32 i32 \_\_\_: 64";
    for pair in [[short, long], [long, short]] {
        let decls = format!("struct Pack<.T>:\n    x %.T\n{}\n{}", pair[0], pair[1]);
        let src = mixed_source(&decls, "0");
        assert_eq!(run_main_i32(&src), 0, "{src}");
    }
}

#[test]
fn equal_arity_integer_overloads_respect_ascriptions_and_range() {
    let byte = r"fn select %fn u8 i32 \_: 8";
    let narrow = r"fn select %fn i32 i32 \_: 32";
    let wide = r"fn select %fn i64 i32 \_: 64";
    for decls in [[byte, narrow, wide], [wide, narrow, byte]] {
        for (expr, expected) in [
            ("select 1", 32),
            ("select %i32 1", 32),
            ("select %u8 1", 8),
            ("select %i64 1", 64),
            ("let n %i64 1\n    n |> select", 64),
            ("2147483648 |> select", 64),
        ] {
            let src = mixed_source(&decls.join("\n"), expr);
            assert_eq!(run_main_i32(&src), expected, "{src}");
        }
    }
}

#[test]
fn a_later_argument_can_exclude_a_longer_prefix() {
    for short in [
        r"fn select %fn i32 fn bool i32 \a\b: 1",
        r"fn select <.T> %fn .T fn .T i32 \a\b: 1",
    ] {
        let generic = short.contains(".T");
        let long = if generic {
            r"fn select %fn i32 fn bool fn i32 i32 \a\b\c: c"
        } else {
            r"fn select %fn i32 fn i32 fn i32 i32 \a\b\c: c"
        };
        for pair in [[short, long], [long, short]] {
            let short_arg = if generic { "2" } else { "true" };
            let long_arg = if generic { "true" } else { "2" };
            let declarations = pair.join("\n");
            for (expr, expected) in [
                (format!("third select 1 {short_arg} 3 4"), 4),
                (format!("1 |> select {long_arg} 5"), 5),
            ] {
                let source = mixed_source(&declarations, &expr);
                assert_eq!(run_main_i32(&source), expected, "{source}");
            }
        }
    }
}

#[test]
fn a_generic_result_propagates_the_possible_character_types() {
    let first = r"fn transform %fn i32 i32 \x: x";
    let second = r"fn transform %fn bool bool \x: x";
    for pair in [[first, second], [second, first]] {
        let defs = format!(r"{}
fn keep <.T> %fn .T .T \x: x
fn show %fn i32 i32 \x: x
fn show %fn bool i32 \b: if b 1 0", pair.join("\n"));
        for expr in [
            "show transform keep 'A'",
            "transform keep 'A' |> show",
            "keep 'A' |> transform |> show",
            "'A' |> keep |> transform |> show",
            "show transform keep keep 'A'",
        ] {
            let src = pipeline_source(&defs, expr, "x");
            typecheck_src_with_target(&src, CompileTarget::Llvm);
            assert_eq!(run_main_i32(&src), 65, "{expr}");
            let typed = pipeline_source(&defs, &expr.replace("'A'", "%char 'A'"), "0");
            let ds = diagnostics_for_src_with_target(&typed, CompileTarget::Wasm);
            assert!(ds.iter().any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch)), "{typed}\n{ds:?}");
        }
    }
}

#[test]
fn a_character_passed_through_a_generic_call_respects_ranges_and_reports_the_consumer() {
    for other in ["u8", "char"] {
        let defs = format!(r"fn keep <.T> %fn .T .T \x: x
fn transform %fn i32 i32 \x: x
fn transform %fn {other} bool \_: true
fn show %fn i32 i32 \x: x
fn show %fn bool i32 \b: if b 1 0");
        for expr in [
            "show transform keep 'A'",
            "transform keep 'A' |> show",
            "keep 'A' |> transform |> show",
            "'A' |> keep |> transform |> show",
        ] {
            let src = pipeline_source(&defs, expr, "0");
            let errors = diagnostics_for_src_with_target(&src, CompileTarget::Wasm)
                .into_iter().filter(|d| d.severity == Severity::Error).collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{src}\n{errors:?}");
            let diagnostic = &errors[0];
            assert_eq!(diagnostic.code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous));
            let span = diagnostic.primary.span;
            assert_eq!(&src[span.start as usize..span.end as usize], "transform");
            assert!(diagnostic.secondary.iter().any(|label| {
                &src[label.span.start as usize..label.span.end as usize] == "'A'"
            }));
            if other == "u8" {
                let wide = pipeline_source(&defs, &expr.replace('A', "雪"), "x");
                assert_eq!(run_main_i32(&wide), '雪' as i32, "{wide}");
            }
        }
    }
}

#[test]
fn a_character_constrains_other_arguments_in_either_position() {
    for alternative in ["bool", "u8", "char"] {
        let other = if alternative == "bool" { "true" } else { "'B'" };
        let defs = format!(r#"fn keep <.T> %fn .T .T \x: x
fn choose <.T> %fn .T fn .T .T \x\_: x
fn first <.T> %fn .T fn i32 .T \x\_: x
fn second <.T> %fn i32 fn .T .T \_\x: x
fn pair %fn i32 fn i32 i32 \n\_: n
fn pair %fn {alternative} fn {alternative} i32 \_\_: 3
fn parse %fn str i32 \_: 17
fn parse %fn str {alternative} \_: {other}"#);
        for name in ["pair", "choose"] {
            for (expr, expected) in [
                (r#"OP 'A' parse "a""#, 65),
                (r#"OP keep 'A' parse "a""#, 65),
                (r#"'A' |> OP parse "a""#, 65),
                (r#"'A' |> keep |> OP parse "a""#, 65),
                (r#"OP parse "a" 'A'"#, 17),
                (r#"OP parse "a" keep 'A'"#, 17),
                (r#"OP keep parse "a" 'A'"#, 17),
                (r#"OP %. keep parse "a" 'A'"#, 17),
                (r#"OP keep %. keep parse "a" 'A'"#, 17),
                (r#"OP keep %. first parse "a" 1 'A'"#, 17),
                (r#"'A' |> OP keep %. parse "a""#, 65),
                (r#"OP keep 'A' keep parse "a""#, 65),
                (r#"OP keep keep parse "a" keep 'A'"#, 17),
                (r#"OP first parse "a" 1 'A'"#, 17),
                (r#"OP second 1 parse "a" 'A'"#, 17),
                (r#"OP keep 'A' second 1 parse "a""#, 65),
                (r#"parse "a" |> OP 'A'"#, 17),
                (r#""a" |> parse |> OP 'A'"#, 17),
            ] {
                let expr = expr.replace("OP", name);
                let src = pipeline_source(&defs, &expr, "x");
                if alternative == "bool" {
                    assert_eq!(run_main_i32(&src), expected, "{src}");
                    continue;
                }
                let rejected = pipeline_source(&defs, &expr, "0");
                let ds = diagnostics_for_src_with_target(&rejected, CompileTarget::Wasm);
                let errors = ds.iter().filter(|d| d.severity == Severity::Error).collect::<Vec<_>>();
                assert_eq!(errors.len(), 1, "{rejected}\n{ds:?}");
                assert_eq!(errors[0].code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous));
                let span = errors[0].primary.span;
                assert_eq!(&rejected[span.start as usize..span.end as usize], "parse");
                if name == "pair" && (expr.contains("keep 'A'") || expr.starts_with("'A' |> keep")) {
                    assert!(errors[0].secondary.iter().any(|label| {
                        &rejected[label.span.start as usize..label.span.end as usize] == "'A'"
                    }), "{rejected}\n{ds:?}");
                }
                let explicit = src.replace("'A'", "%i32 'A'");
                if name == "pair" && expr.starts_with("'A' |>") {
                    // 先頭の注釈はパイプ全体の結果にかかり、同じ結果を返す二つの
                    // pair の引数を区別しない。引数だけを固定するには束縛を使う。
                    let ds = diagnostics_for_src_with_target(&explicit, CompileTarget::Wasm);
                    assert!(ds.iter().any(|d| {
                        d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)
                    }), "{explicit}\n{ds:?}");
                    let bound = src.replace("let x 'A' |>", "let c %i32 'A'\n    let x c |>");
                    assert_eq!(run_main_i32(&bound), expected, "{bound}");
                } else {
                    assert_eq!(run_main_i32(&explicit), expected, "{explicit}");
                }
                if alternative == "u8" {
                    let wide = src.replace('A', "雪");
                    let value = if expected == 65 { '雪' as i32 } else { expected };
                    assert_eq!(run_main_i32(&wide), value, "{wide}");
                }
            }
        }
    }
}

#[test]
fn only_bijective_character_and_result_choices_share_an_error() {
    let mut definitions = vec![
        r"fn keep <.T> %fn .T .T \x: x",
        r"fn parse %fn str i32 \_: 17",
        r"fn parse %fn str char \_: 'x'",
        r"fn op %fn i32 fn char i32 \_\_: 1",
        r"fn op %fn char fn i32 i32 \_\_: 2",
    ];
    for extra in [
        None,
        Some(r"fn op %fn i32 fn i32 i32 \_\_: 3"),
        Some(r"fn op %fn char fn char i32 \_\_: 4"),
    ] {
        definitions.extend(extra);
        for expr in [
            r#"op keep 'A' parse "a""#,
            r#"op parse "a" keep 'A'"#,
            r#"'A' |> keep |> op parse "a""#,
        ] {
            let src = pipeline_source(&definitions.join("\n"), expr, "0");
            let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
            let mut marked = ds.iter().filter(|d| d.severity == Severity::Error).map(|d| {
                assert_eq!(d.code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous));
                let span = d.primary.span;
                &src[span.start as usize..span.end as usize]
            }).collect::<Vec<_>>();
            marked.sort();
            if extra.is_none() {
                assert_eq!(marked, ["parse"], "{src}\n{ds:?}");
            } else {
                assert_eq!(marked, ["op", "parse"], "{src}\n{ds:?}");
            }
        }
    }
}

#[test]
fn an_explicit_character_type_ends_literal_inference() {
    let character = r"fn select %fn char i32 \c: 1";
    let integer = r"fn select %fn i32 i32 \c: 2";
    let byte = r"fn select %fn u8 i32 \c: 3";
    for decls in [[character, integer, byte], [byte, integer, character]] {
        let declarations = decls.join("\n");
        for (expr, expected) in [
            ("select %char 'x'", 1),
            ("select %i32 'x'", 2),
            ("select %u8 'x'", 3),
            ("let c %char 'x'\n    select c", 1),
        ] {
            let source = mixed_source(&declarations, expr);
            assert_eq!(run_main_i32(&source), expected, "{source}");
        }
    }
    let source = mixed_source(&[integer, byte].join("\n"), "select 'あ'");
    assert_eq!(run_main_i32(&source), 2);
}

#[test]
fn anonymous_ascriptions_keep_contextual_character_candidates() {
    let integer = r"fn select %fn i32 i32 \c: c";
    let byte = r"fn select %fn u8 i32 \c: 3";
    for pair in [[integer, byte], [byte, integer]] {
        let declarations = pair.join("\n");
        for expression in ["select %. '雪'", "select %. %. '雪'", "select %i32 %. '雪'"] {
            let source = mixed_source(&declarations, expression);
            assert_eq!(run_main_i32(&source), '雪' as i32, "{source}");
        }
        for (expression, code) in [
            ("select %. 'ÿ'", "type.overload.ambiguous"),
            ("select %char %. '雪'", "type.overload.no_match"),
            ("select %u8 %. '雪'", "type.literal.char_out_of_range"),
        ] {
            let source = mixed_source(&declarations, expression);
            let diagnostics = diagnostics_for_src_with_target(&source, CompileTarget::Wasm);
            let errors = diagnostics.iter().filter(|d| d.severity == Severity::Error)
                .map(|d| d.code.as_str()).collect::<Vec<_>>();
            assert_eq!(errors, [code], "{source}\n{diagnostics:#?}");
        }
    }
}

#[test]
fn anonymous_ascriptions_keep_the_original_constraint_and_span() {
    let byte = r"fn select %fn u8 i32 \c: 3";
    for expression in ["select %. 'ÿ'", "select %. %u8 'ÿ'", "select %u8 %. 'ÿ'"] {
        let source = mixed_source(byte, expression);
        assert_eq!(run_main_i32(&source), 3, "{source}");
    }
    for (expression, code, marked) in [
        ("select %. %char '雪'", "type.overload.no_match", "'雪'"),
        ("select %. %i32 '雪'", "type.overload.no_match", "'雪'"),
        ("select %. %. true", "type.overload.no_match", "true"),
        ("select %. '雪'", "type.literal.char_out_of_range", "'雪'"),
        ("select %. %u8 '雪'", "type.literal.char_out_of_range", "'雪'"),
        ("select %u8 %. true", "type.annotation.mismatch", "%u8"),
    ] {
        let source = mixed_source(byte, expression);
        let diagnostics = diagnostics_for_src_with_target(&source, CompileTarget::Wasm);
        let errors = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| {
                let span = d.primary.span;
                (d.code.as_str(), &source[span.start as usize..span.end as usize])
            })
            .collect::<Vec<_>>();
        assert_eq!(errors, [(code, marked)], "{source}\n{diagnostics:#?}");
    }
}

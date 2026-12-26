use super::*;

fn source(reverse: bool, expression: &str) -> String {
    let mut defs = [
        r"fn make %fn i32 bool \_: true",
        r"fn make %fn i32 i32 \x: x",
        r"fn pair %fn bool fn bool i32 \_\x: if x 23 17",
        r"fn pair %fn i32 fn i32 i32 \_\x: x",
    ];
    if reverse {
        defs.reverse();
    }
    format!(
        "#entry main\n#target core\n#no_prelude\n{}\nfn main %fn void i32 \\void:\n    {expression}\n",
        defs.join("\n")
    )
}

#[test]
fn earlier_arguments_constrain_nested_calls_with_or_without_parentheses() {
    for reverse in [false, true] {
        for (expr, value) in [
            ("pair true make 7", 23),
            ("pair true (make 7)", 23),
            ("pair true ((make 7))", 23),
            ("pair 9 (make 7)", 7),
            ("true |> pair (make 7)", 23),
            ("let b %bool (make 7)\n    if b 23 17", 23),
            ("let b %bool ((make 7))\n    if b 23 17", 23),
            ("(make 7)", 7),
        ] {
            assert_eq!(run_main_i32(&source(reverse, expr)), value, "{expr}");
        }
    }
}

#[test]
fn grouped_pipe_sources_take_the_input_type_of_the_next_stage() {
    for reverse in [false, true] {
        for expr in ["(make 7) |> pair true", "((make 7)) |> pair true"] {
            assert_eq!(run_main_i32(&source(reverse, expr)), 23, "{expr}");
        }
    }
}

#[test]
fn a_pipe_result_cannot_choose_an_unrelated_input_or_break_a_tie() {
    for expr in [
        "let x (make 7)\n    1",
        "(make 7) |> discard",
        "let ignored %i32 (make 7) |> discard\n    ignored",
    ] {
        let src =
            source(false, expr).replace("fn main", "fn discard <.T> %fn .T i32 \\_: 0\nfn main");
        let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
        assert!(
            ds.iter()
                .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)),
            "{expr} {ds:?}"
        );
    }
}

#[test]
fn an_explicit_inner_annotation_cannot_be_ignored_to_match_the_outer_call() {
    let src = source(true, "pair true (%i32 make 7)");
    let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
    assert!(
        ds.iter()
            .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch)),
        "{ds:?}"
    );
}

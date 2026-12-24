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

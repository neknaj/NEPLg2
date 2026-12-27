use super::*;

fn program(reverse: bool, body: &str) -> String {
    let mut defs = [
        r"fn read %fn i32 bool \_: true",
        r"fn read %fn i32 i32 \x: x",
        r"fn pair %fn bool fn bool i32 \x\_: if x 23 17",
        r"fn pair %fn i32 fn i32 i32 \x\_: x",
    ];
    if reverse {
        defs.reverse();
    }
    format!(
        r"#entry main
#target core
#no_prelude
{}
fn identity <.T> %fn .T .T \x: x
fn given %fn i32 i32 \x: x
fn number %fn void i32 \void: 11
fn main %fn void i32 \void:
    {body}
",
        defs.join("\n")
    )
}

#[test]
fn prefix_and_pipe_use_the_same_later_value_to_choose_a_nested_call() {
    for reverse in [false, true] {
        for (expr, expected) in [
            ("pair read 7 true", 23),
            ("pair (read 7) 42", 7),
            ("pair ((read 7)) true", 23),
            ("pair identity read 7 42", 7),
            ("read 7 |> pair 42", 7),
            ("let flag true\n    pair read 7 flag", 23),
            ("pair (identity read 7) (given 42)", 7),
            ("pair (read 7) given 42", 7),
            ("pair (read 7) (identity true)", 23),
            ("pair (read 7) %i32 42", 7),
            ("pair (read 7) (%bool true)", 23),
            ("pair read 7 number", 7),
            ("pair read 7 (number)", 7),
            ("read 7 |> pair given 42", 7),
            ("read 7 |> pair (identity true)", 23),
        ] {
            assert_eq!(run_main_i32(&program(reverse, expr)), expected, "{expr}");
        }
    }
}

#[test]
fn a_type_shared_by_the_first_and_last_parameters_crosses_intermediate_calls() {
    let defs = r"fn select <.T> %fn bool fn .T fn i32 fn .T .T \_\value\_\_: value";
    for expr in [
        "select true (read 7) 8 9",
        "select true identity read 7 8 9",
        "select true (read 7) (given 8) 9",
        "select true (read 7) given 8 9",
    ] {
        let src = program(false, &format!("let n {expr}\n    given n"))
            .replace("fn main", &format!("{defs}\nfn main"));
        assert_eq!(run_main_i32(&src), 7, "{expr}");
    }
    let src = program(false, "let n choose (read 7) @given 9\n    given n").replace(
        "fn main",
        "fn choose <.T> %fn .T fn fn i32 i32 fn .T .T \\x\\_\\_: x\nfn main",
    );
    assert_eq!(run_main_i32(&src), 7);
}

#[test]
fn a_character_needs_its_own_type_before_it_can_decide_a_prior_call() {
    let src = program(false, "pick (read 7) 'a'").replace(
        "fn main",
        r"fn pick %fn bool fn i32 i32 \_\_: 23
fn pick %fn i32 fn u8 i32 \x\_: x
fn main",
    );
    let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
    assert!(
        ds.iter()
            .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)),
        "{ds:#?}"
    );
    assert_eq!(run_main_i32(&src.replace("'a'", "%u8 'a'")), 7);
    assert_eq!(run_main_i32(&src.replace("'a'", "%i32 'a'")), 23);
}

#[test]
fn equivalent_calls_preserve_the_definition_type_arguments_and_effect() {
    use nepl_core::ast::Effect;
    use nepl_core::hir::{FuncRef, HirBody, HirExprKind};

    let src = r"#entry main
#target core
#no_prelude
fn read %fn i32 bool \_: true
fn read %impure fn i32 i32 \x: x
fn given %impure fn i32 i32 \x: x
fn keep <.T> %fn .T fn .T .T \x\_: x
fn main %impure fn void i32 \void:
    let a keep read 7 given 42
    let b keep (read 7) (given 42)
    let c read 7 |> keep given 42
    c
";
    let checked = typecheck_src_with_target(src, CompileTarget::Wasm);
    let functions = checked.module.as_ref().unwrap().functions.as_slice();
    let main = functions.iter().find(|f| f.origin_name == "main").unwrap();
    let HirBody::Block(block) = &main.body else {
        panic!("expected a block");
    };
    let int = checked.types.i32();
    let mut calls = Vec::new();
    for line in &block.lines[..3] {
        let HirExprKind::Let { value, .. } = &line.expr.kind else {
            panic!("expected a binding");
        };
        let HirExprKind::Call { args, .. } = &value.kind else {
            panic!("expected a direct call");
        };
        assert_eq!(args.len(), 2);
        for (expr, name, effect, expected) in [
            (&**value, "keep", Effect::Pure, vec![int]),
            (&args[0], "read", Effect::Impure, vec![]),
            (&args[1], "given", Effect::Impure, vec![]),
        ] {
            let HirExprKind::Call {
                callee: FuncRef::User(symbol, types, id),
                ..
            } = &expr.kind
            else {
                panic!("expected a direct {name} call");
            };
            let definition = functions.iter().find(|f| f.name == *symbol).unwrap();
            assert_eq!(definition.origin_name, name);
            assert_eq!(definition.effect, effect);
            assert!(checked.types.same_type(expr.ty, int));
            assert_eq!(types, &expected);
            calls.push((symbol, id));
        }
    }
    assert_eq!(calls[..3], calls[3..6]);
    assert_eq!(calls[..3], calls[6..]);
}

#[test]
fn unrelated_values_and_later_statements_cannot_solve_a_nested_overload() {
    for expression in [
        "ignore (read 7) 42",
        "let x (read 7)\n    pair x 42",
        "let x (read 7)\n    42",
        "ignore (read 7) (given 42)",
    ] {
        let src = program(false, expression).replace(
            "fn main",
            "fn ignore <.A, .B> %fn .A fn .B i32 \\_\\_: 0\nfn main",
        );
        let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
        assert!(
            ds.iter()
                .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)),
            "{src}\n{ds:#?}"
        );
    }
}

#[test]
fn an_inner_ascription_keeps_priority_over_a_later_argument() {
    let src = program(false, "pair (%bool read 7) 42");
    let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
    assert!(
        ds.iter()
            .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch)),
        "{src}\n{ds:#?}"
    );
}

#[test]
fn vec_push_determines_the_element_of_an_empty_input() {
    for expr in [
        "unwrap_ok push (unwrap_ok new) 42",
        "%Vec . unwrap_ok push unwrap_ok new 42",
        "%Vec . unwrap_ok push (unwrap_ok with_capacity 1) 42",
        "%Vec . new |> unwrap_ok |> push 42 |> unwrap_ok",
    ] {
        let src = format!(
            r#"#entry main
#target std
#no_prelude
#import "alloc/collections/vec" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let items {expr}
    let n len &items
    free items
    n
"#
        );
        assert_eq!(harness::run_main_wasi_i32(&src), 1, "{expr}");
    }
}

#[test]
fn final_nullary_call_is_independent_of_import_order() {
    for reversed in [false, true] {
        let mut defs = [
            r#"#import "core/math/i32/arith" as {add as seed}"#,
            r"fn seed %fn void Data \void: Data 42",
        ];
        if reversed {
            defs.reverse();
        }
        for expr in ["value seed", "value (seed)", "seed |> value", "seed 40 2"] {
            let src = format!(
                r"#entry main
#target core
#no_prelude
struct Data:
    id %i32
{}
fn value %fn Data i32 \x: x.id
fn main %fn void i32 \void:
    {expr}
",
                defs.join("\n"),
            );
            assert_eq!(run_main_i32(&src), 42, "{src}");
        }
    }
}

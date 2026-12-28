use super::*;

fn program(reverse: bool, body: &str) -> String {
    let mut declarations = [
        r"fn read %fn i32 i32 \x: x",
        r"fn read %fn i32 bool \_: true",
        r"fn step %fn i32 i32 \x: x",
        r"fn step %fn bool fn i32 i32 \flag\x: if flag x 9",
        r"fn branch %fn i32 bool \_: true",
        r"fn branch %fn bool fn i32 i32 \_\_: 33",
        r"fn gate %fn i32 i32 \x: x",
        r"fn gate %fn bool fn i32 bool \flag\_: flag",
        r"fn next %fn i32 fn i32 i32 \_\x: x",
        r"fn next %fn i32 fn bool fn i32 i32 \a\flag\x: if flag x a",
    ];
    if reverse {
        declarations.reverse();
    }
    format!(
        r"#entry main
#target core
#no_prelude
{}
fn keep <.T> %fn .T .T \x: x
fn first <.T> %fn .T fn i32 .T \x\_: x
fn choose <.T> %fn .T fn .T .T \x\_: x
fn main %fn void i32 \void:
    {body}
",
        declarations.join("\n")
    )
}

#[test]
fn remaining_operands_constrain_the_nested_call_in_both_orders() {
    for reverse in [false, true] {
        for (body, expected) in [
            ("%i32 keep step read 5", 5),
            ("%i32 keep step read 5 7", 7),
            ("%i32 first step read 5 7", 5),
            ("%i32 first step read 5 7 9", 7),
            ("%i32 choose step read 5 7", 5),
            ("%i32 choose step read 5 7 9", 7),
            ("let x choose step read 5 7\n    x", 5),
            ("let x choose step read 5 7 9\n    x", 7),
            ("%i32 first keep step read 5 keep 7", 5),
            ("%i32 first keep step read 5 7 keep 9", 7),
            ("%i32 first first step read 5 7 9", 5),
            ("%i32 first first step read 5 7 9 11", 7),
            ("step read 5 |> keep", 5),
            ("step read 5 7 |> keep", 7),
        ] {
            let src = program(reverse, body);
            assert_eq!(run_main_i32(&src), expected, "{src}");
        }
    }
}

#[test]
fn different_boundaries_of_two_calls_must_agree_on_the_inner_result() {
    for reverse in [false, true] {
        let src = program(reverse, "step branch read 5 7");
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            let ds = diagnostics_for_src_with_target(&src, target);
            let errors: Vec<_> = ds.iter().filter(|d| d.severity == Severity::Error).collect();
            assert_eq!(errors.len(), 1, "{src}\n{ds:#?}");
            assert_eq!(
                errors[0].code,
                DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous),
                "{src}\n{ds:#?}"
            );
            let at = src.rfind("read").unwrap();
            let span = errors[0].primary.span;
            assert_eq!((span.start as usize, span.end as usize), (at, at + 4));
        }
        for (body, expected) in [
            ("step branch %i32 read 5 7", 7),
            ("step branch %bool read 5 7", 33),
        ] {
            let src = program(reverse, body);
            assert_eq!(run_main_i32(&src), expected, "{src}");
        }
    }
}

#[test]
fn only_the_selected_call_contributes_its_effect() {
    for reverse in [false, true] {
        let source = |body| {
            program(reverse, body).replace(
                "fn step %fn bool fn i32 i32",
                "fn step %impure fn bool impure fn i32 i32",
            )
        };
        let pure = source("choose step read 5 7");
        assert_eq!(run_main_i32(&pure), 5, "{pure}");
        let impure = source("choose step read 5 7 9");
        let ds = diagnostics_for_src_with_target(&impure, CompileTarget::Wasm);
        let errors: Vec<_> = ds.iter().filter(|d| d.severity == Severity::Error).collect();
        assert_eq!(errors.len(), 1, "{impure}\n{ds:#?}");
        assert_eq!(errors[0].code.as_str(), "effect.pure.calls_impure");
        let span = errors[0].primary.span;
        assert_eq!(&impure[span.start as usize..span.end as usize], "step");
    }
}

#[test]
fn an_inner_annotation_keeps_the_outer_operand_boundary() {
    for reverse in [false, true] {
        for (body, expected) in [
            ("first %i32 step read 5 7", 5),
            ("first %i32 step read 5 7 9", 7),
            ("first %i32 %. step read 5 keep 7", 5),
            ("first first %i32 step read 5 7 9", 5),
            ("first first %i32 step read 5 7 9 11", 7),
            ("first %i32 next 41 read 5 7", 5),
            ("first %i32 next 41 read 5 7 9", 7),
            ("%i32 gate branch read 5 7", 33),
            ("let v %bool gate branch read 5 7\n    if v 11 12", 11),
        ] {
            let src = program(reverse, body);
            assert_eq!(run_main_i32(&src), expected, "{src}");
        }
    }
}

#[test]
fn a_later_operand_of_varying_arity_constrains_a_prior_call() {
    for reverse in [false, true] {
        for (body, expected) in [
            ("let x choose read 5 step 7\n    x", 5),
            ("let x choose read 5 step true 7\n    x", 5),
            ("let x choose read 5 keep step true 7\n    x", 5),
            ("let x choose read 5 branch 7\n    if x 11 12", 11),
            ("let x choose read 5 branch true 7\n    x", 5),
            ("let x first choose read 5 branch 7 9\n    if x 11 12", 11),
            ("let x choose read 5 step read 7 9\n    x", 5),
        ] {
            let src = program(reverse, body);
            assert_eq!(run_main_i32(&src), expected, "{src}");
        }
    }
}

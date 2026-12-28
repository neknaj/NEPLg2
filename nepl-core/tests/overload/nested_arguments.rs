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
fn earlier_arguments_constrain_nested_calls_in_prefix_order() {
    for reverse in [false, true] {
        for (expr, value) in [
            ("pair true make 7", 23),
            ("pair %bool true make 7", 23),
            ("pair true make %i32 7", 23),
            ("pair 9 make 7", 7),
            ("true |> pair make 7", 23),
            ("let b %bool make 7\n    if b 23 17", 23),
            ("let b %bool make %i32 7\n    if b 23 17", 23),
            ("make 7", 7),
        ] {
            assert_eq!(run_main_i32(&source(reverse, expr)), value, "{expr}");
        }
    }
}

#[test]
fn pipe_sources_take_the_input_type_of_the_next_stage() {
    for reverse in [false, true] {
        for expr in ["make 7 |> pair true", "7 |> make |> pair true"] {
            assert_eq!(run_main_i32(&source(reverse, expr)), 23, "{expr}");
        }
    }
}

#[test]
fn a_pipe_result_cannot_choose_an_unrelated_input_or_break_a_tie() {
    for expr in [
        "let x make 7\n    1",
        "make 7 |> discard",
        "let ignored %i32 make 7 |> discard\n    ignored",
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
    let src = source(true, "pair true %i32 make 7");
    let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
    assert!(
        ds.iter()
            .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch)),
        "{ds:?}"
    );
}

#[test]
fn nested_cast_preserves_the_outer_result_annotation() {
    for expression in [
        "%i32 cast add first %i64 cast %i32 second",
        "%i32 cast %i64 add first %i64 cast second",
        "%i32 cast add first %i64 cast second",
    ] {
        let src = format!(
            r#"#target core
#entry main
#import "core/math" as *
#import "core/cast" as *
fn main %fn void i32 \void:
    let first %i64 cast 21
    let second 21
    let order if false 0 {expression}
    order
"#
        );
        assert_eq!(run_main_i32(&src), 42, "{expression}");
    }
}

#[test]
fn result_expectations_resume_after_each_annotated_argument() {
    for reverse in [false, true] {
        for (expr, value) in [
            ("let x %bool %bool make 7\n    if x 23 17", 23),
            ("let x %bool make %i32 7\n    if x 23 17", 23),
            ("let x %bool make %i32 make 7\n    if x 23 17", 23),
            ("let x %bool make %i32 make %i32 make 7\n    if x 23 17", 23),
            ("pair %bool make %i32 make 7 %bool make 9", 23),
            ("make %i32 make 7", 7),
            ("let x %bool make %i32 make 7 |> invert\n    if x 23 17", 17),
        ] {
            let src = source(reverse, expr).replace(
                "fn main",
                "fn invert %fn bool bool \\x: if x false true\nfn main",
            );
            assert_eq!(run_main_i32(&src), value, "{expr}");
        }
    }
}

#[test]
fn a_local_annotation_alone_cannot_choose_the_result_of_an_outer_call() {
    for reverse in [false, true] {
        let src = source(reverse, "let ignored make %i32 make 7\n    1");
        let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
        let ambiguous: Vec<_> = ds
            .iter()
            .filter(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous))
            .collect();
        assert_eq!(ambiguous.len(), 1, "{ds:?}");
        assert_eq!(
            ambiguous[0].primary.span.start as usize,
            src.find("make %i32").unwrap()
        );
    }
}

#[test]
fn conflicting_result_annotations_keep_the_outer_annotation_span() {
    for expr in [
        "let x %bool %i32 make 7\n    0",
        "let x %bool given %i32 make 7\n    0",
    ] {
        let src = source(false, expr).replace("fn main", "fn given %fn i32 i32 \\x: x\nfn main");
        let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
        let errors = ds
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{ds:?}");
        assert_eq!(
            errors[0].code,
            DiagnosticCode::Type(TypeDiagnosticCode::AnnotationMismatch)
        );
        let span = errors[0].primary.span;
        assert_eq!(&src[span.start as usize..span.end as usize], "%bool");
    }
}

#[test]
fn disjoint_result_types_report_the_producer_and_the_consumer_without_annotation_advice() {
    for reverse in [false, true] {
        let mut defs = [
            r#"fn choose %fn i32 str \_: "text""#,
            r"fn choose %fn i32 bool \_: true",
            r"fn read %fn i32 i32 \x: x",
            r"fn read %fn &i32 i32 \x: *x",
        ];
        if reverse {
            defs.reverse();
        }
        let src = format!(
            "#entry main\n#target core\n#no_prelude\n{}\nfn main %fn void i32 \\void:\n    read choose 17\n",
            defs.join("\n")
        );
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            let ds = diagnostics_for_src_with_target(&src, target);
            let errors = ds.iter().filter(|d| d.severity == Severity::Error).collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{src}\n{ds:#?}");
            let error = errors[0];
            assert_eq!(error.code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch));
            assert_eq!(error.primary.span.start as usize, src.rfind("choose").unwrap());
            assert!(error.secondary.iter().any(|label| label.span.start as usize == src.rfind("read").unwrap()));
            for ty in ["bool", "str", "i32", "&i32"] {
                assert!(error.message.contains(ty), "{error:#?}");
            }
            assert!(error.helps.is_empty(), "{error:#?}");
        }
    }
}

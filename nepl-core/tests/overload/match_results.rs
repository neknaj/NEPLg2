use super::{diagnostics_for_src_with_target, run_main_i32};
use nepl_core::diagnostic::Severity;
use nepl_core::diagnostic_codes::{DiagnosticCode, TypeDiagnosticCode};
use nepl_core::CompileTarget;

fn cases(body: &str) -> [String; 2] {
    let a = r"fn pick %fn i32 bool \_: true";
    let b = r"fn pick %fn i32 i32 \n: n";
    [(a, b), (b, a)].map(|(a, b)| {
        format!(
            r#"#entry main
#target core
#no_prelude
enum Item:
    Number %i32
    Empty
{a}
{b}
fn keep %fn i32 i32 \n: n
fn main %fn void i32 \void:
    {body}
"#
        )
    })
}

#[test]
fn result_context_reaches_each_match_arm_independently() {
    for (body, expected) in [
        ("match true:\n        true:\n            pick 12\n        false:\n            pick 17",12),
        ("match 6:\n        5:\n            pick 12\n        _:\n            17 |> pick",17),
        ("match Item::Number 21:\n        Item::Number n:\n            pick n\n        _:\n            pick 15",21),
        ("match Item::Empty:\n        Item::Number n:\n            pick n\n        Item::Empty:\n            pick 19",19),
        ("let x %i32 match false:\n        true:\n            pick 12\n        _:\n            pick 25\n    x",25),
        ("keep match true:\n        true:\n            pick 13\n        _:\n            pick 12",13),
        ("match true:\n        true:\n            match Item::Number 23:\n                Item::Number n:\n                    pick n\n                _:\n                    pick 0\n        _:\n            pick 11",23),
    ] {
        for source in cases(body) {
            assert_eq!(run_main_i32(&source),expected,"{source}");
        }
    }
}

#[test]
fn result_context_does_not_select_a_scrutinee_or_a_discarded_call() {
    for body in [
        "match pick 1:\n        _:\n            12",
        "match true:\n        true:\n            let x pick 1\n            12\n        _:\n            17",
        "let x match true:\n        true:\n            pick 1\n        _:\n            pick 2\n    12",
    ] {
        for source in cases(body) {
            for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
                let diagnostics=diagnostics_for_src_with_target(&source,target);
                assert!(diagnostics.iter().any(|d|d.severity==Severity::Error && d.code==DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)), "{source}\n{diagnostics:#?}");
            }
        }
    }
}

#[test]
fn nonreturning_arm_does_not_hide_disagreement_between_returning_arms() {
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        for first in [
            "#intrinsic \"unreachable\" <> ()",
            "%i32 stop",
        ] {
            let body = format!("let value match 1:\n        0:\n            {first}\n        1:\n            37\n        _:\n            true\n    17");
            let source = &cases(&body)[0].replace("fn main", "fn stop %fn void never \\void:\n    #intrinsic \"unreachable\" <> ()\nfn main");
            let diagnostics = diagnostics_for_src_with_target(source, target);
            let diag = diagnostics
                .iter()
                .find(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::MatchArmsMismatch))
                .unwrap_or_else(|| panic!("{source}\n{diagnostics:#?}"));
            let text = |s: nepl_core::span::Span| &source[s.start as usize..s.end as usize];
            assert_eq!(text(diag.primary.span), "true");
            assert_eq!(text(diag.secondary[0].span), "37");
            assert!(diag.message.contains("`i32`") && diag.message.contains("`bool`"));
            assert!(!diag.helps.is_empty());
        }
    }
}

#[test]
fn enclosing_result_type_reaches_each_block_argument() {
    for (body, expected) in [
        ("if:\n        true\n        then:\n            pick 12\n        else:\n            pick 17", 12),
        ("if false:\n        then:\n            pick 12\n        else:\n            17 |> pick", 17),
        ("let x %i32 if:\n        true\n        then:\n            pick 8\n        else:\n            pick 4\n    x", 8),
        ("keep if:\n        false\n        then:\n            pick 6\n        else:\n            pick 11", 11),
    ] {
        for src in cases(body) {
            assert_eq!(run_main_i32(&src), expected, "{src}");
        }
    }
}

#[test]
fn incompatible_if_results_are_rejected_with_and_without_an_expected_type() {
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        for body in [
            "if:\n        true\n        then:\n            pick 12\n        else:\n            false",
            "let value if:\n        false\n        then:\n            37\n        else:\n            false\n    17",
            "let value if:\n        false\n        then:\n            true\n        else:\n            37\n    17",
            "keep if:\n        true\n        then:\n            pick 12\n        else:\n            false",
        ] {
            for src in cases(body) {
                let diagnostics = diagnostics_for_src_with_target(&src, target);
                let errors = diagnostics.iter().filter(|d| d.severity == Severity::Error).collect::<Vec<_>>();
                assert_eq!(errors.len(), 1, "{src}\n{diagnostics:#?}");
                let d = errors[0];
                assert_eq!(d.code, DiagnosticCode::Type(TypeDiagnosticCode::IfBranchesMismatch), "{src}\n{diagnostics:#?}");
                let text = |s: nepl_core::span::Span| &src[s.start as usize..s.end as usize];
                let yes = body.split("then:\n            ").nth(1).unwrap().lines().next().unwrap();
                let no = body.split("else:\n            ").nth(1).unwrap().lines().next().unwrap();
                assert_eq!(text(d.primary.span), no, "{src}\n{diagnostics:#?}");
                assert_eq!(text(d.secondary[0].span), yes.split_whitespace().next().unwrap(), "{src}\n{diagnostics:#?}");
                assert!(d.message.contains("`i32`") && d.message.contains("`bool`"));
            }
        }
    }
}

#[test]
fn diverging_if_arm_does_not_prevent_selection_in_the_other_arm() {
    for (condition, yes, no) in [
        ("true", "pick 12", "#intrinsic \"unreachable\" <> ()"),
        ("false", "#intrinsic \"unreachable\" <> ()", "pick 12"),
    ] {
        let body = format!("if:\n        {condition}\n        then:\n            {yes}\n        else:\n            {no}");
        for src in cases(&body) {
            assert_eq!(run_main_i32(&src), 12, "{src}");
        }
    }
}

#[test]
fn a_loop_prefers_unit_and_reports_incompatible_results_at_the_body() {
    let condition = "while false:\n        pick 12\n    17";
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        for src in cases(condition) {
            let src = src.replace(
                "fn pick %fn i32 bool \\_: true",
                "fn pick %fn bool bool \\_: true",
            );
            let diagnostics = diagnostics_for_src_with_target(&src, target);
            let errors = diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{src}\n{diagnostics:#?}");
            assert_eq!(
                errors[0].code,
                DiagnosticCode::Type(TypeDiagnosticCode::WhileBodyMismatch)
            );
            let unit = src.replace(
                "fn pick %fn bool bool \\_: true",
                "fn pick %fn i32 unit \\_: ()",
            );
            let diagnostics = diagnostics_for_src_with_target(&unit, target);
            assert!(
                !diagnostics.iter().any(|d| d.severity == Severity::Error),
                "{unit}\n{diagnostics:#?}"
            );
        }
    }
}

#[test]
fn explicit_ascription_of_a_block_never_accepts_a_different_type() {
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        for body in [
            "let x %i32 block:\n        true\n    0",
            "let x %i32 if:\n        true\n        then:\n            false\n        else:\n            true\n    0",
            "let x %i32 block:\n        just 1\n    0",
        ] {
            let src = cases(body)[0].replace(
                "fn keep",
                "fn just %fn i32 bool \\_: true\nfn just %fn bool bool \\_: true\nfn keep",
            );
            let diagnostics = diagnostics_for_src_with_target(&src, target);
            let errors = diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{src}\n{diagnostics:#?}");
            let error = errors[0];
            assert_eq!(
                error.code,
                DiagnosticCode::Type(TypeDiagnosticCode::AnnotationMismatch)
            );
            let span = error.primary.span;
            assert_eq!(&src[span.start as usize..span.end as usize], "%i32");
            assert!(error.message.contains("`i32`") && error.message.contains("`bool`"));
        }
    }
}

#[test]
fn discarded_branch_value_is_diagnosed_at_the_semicolon() {
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        for (yes, no, label) in [("12;", "37", "then"), ("37", "12;", "else")] {
            let body = format!("let value %i32 if:\n        true\n        then:\n            {yes}\n        else:\n            {no}\n    value");
            let src = &cases(&body)[0];
            let diagnostics = diagnostics_for_src_with_target(src, target);
            let errors = diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{src}\n{diagnostics:#?}");
            let d = errors[0];
            assert_eq!(
                d.code,
                DiagnosticCode::Type(TypeDiagnosticCode::IfBranchesMismatch)
            );
            let text = |s: nepl_core::span::Span| &src[s.start as usize..s.end as usize];
            assert_eq!(text(d.primary.span), ";", "{src}\n{d:#?}");
            assert_eq!(text(d.secondary[0].span), "37");
            assert!(d.message.contains(label) && d.message.contains("`unit`"));
            assert!(d.helps.iter().any(|h| h.contains("remove the final `;`")));
        }
    }
}

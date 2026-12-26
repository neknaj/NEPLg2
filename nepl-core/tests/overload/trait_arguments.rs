use super::{diagnostics_for_src_with_target, run_main_i32, typecheck_src_with_target};
use nepl_core::ast::Effect;
use nepl_core::diagnostic::Severity;
use nepl_core::diagnostic_codes::{DiagnosticCode, TypeDiagnosticCode};
use nepl_core::hir::{FuncRef, HirBody, HirExprKind};
use nepl_core::CompileTarget;

fn programs(body: &str) -> [String; 2] {
    let a = r"fn read <.T: Number> %fn .T i32 \x: Number::value x";
    let b = r"fn read <.T: Switch> %impure fn .T i32 \x: Switch::value x";
    [(a, b), (b, a)].map(|(first, second)| {
        format!(
            r#"
#entry main
#indent 4
#target core
#no_prelude

trait Number:
    fn value %fn Self i32 \_: 0

trait Switch:
    fn value %fn Self i32 \_: 0

impl Number for i32:
    fn value %fn i32 i32 \n: n

impl Switch for bool:
    fn value %fn bool i32 \b: if b 17 11

{first}
{second}

fn keep %fn i32 i32 \x: x

fn main %impure fn void i32 \void:
    {body}
"#
        )
    })
}

#[test]
fn selected_trait_overload_preserves_identity_types_and_effect_in_hir() {
    for src in programs(
        r"let a read 31
    let b %i32 31 |> read<i32>
    let c keep read<i32> 31
    let d read true
    let e %i32 true |> read<bool>
    let f keep read<bool> true
    f",
    ) {
        let checked = typecheck_src_with_target(&src, CompileTarget::Wasm);
        let module = checked.module.expect("typed module");
        let main = module
            .functions
            .iter()
            .find(|f| f.origin_name == "main")
            .unwrap();
        let HirBody::Block(block) = &main.body else {
            panic!("expected main block");
        };
        let mut identities = Vec::new();
        for (index, line) in block.lines[..6].iter().enumerate() {
            let HirExprKind::Let { value, .. } = &line.expr.kind else {
                panic!("expected let");
            };
            let mut expr = value.as_ref();
            if index % 3 == 2 {
                let HirExprKind::Call { args, .. } = &expr.kind else {
                    panic!("expected enclosing call, got {expr:?}");
                };
                expr = &args[0];
            }
            let HirExprKind::Call {
                callee: FuncRef::User(symbol, types, id),
                args,
            } = &expr.kind
            else {
                panic!("expected read, got {expr:?}");
            };
            let def = module.functions.iter().find(|f| f.name == *symbol).unwrap();
            let (input, effect) = if index < 3 {
                (checked.types.i32(), Effect::Pure)
            } else {
                (checked.types.bool(), Effect::Impure)
            };
            assert_eq!(def.origin_name, "read");
            assert_eq!(def.effect, effect);
            assert!(id.is_some(), "{expr:?}");
            assert_eq!(types.as_slice(), &[input]);
            assert_eq!(args.len(), 1);
            assert!(checked.types.same_type(args[0].ty, input));
            assert!(checked.types.same_type(expr.ty, checked.types.i32()));
            identities.push((symbol, id));
        }
        assert!(identities[..3].iter().all(|i| *i == identities[0]));
        assert!(identities[3..].iter().all(|i| *i == identities[3]));
        assert_ne!(identities[0].0, identities[3].0);
        assert_ne!(identities[0].1, identities[3].1);
        assert_eq!(run_main_i32(&src), 17);
    }
}

#[test]
fn explicit_type_arguments_cannot_bypass_trait_bounds() {
    for src in programs(r#"read<str> "x""#) {
        let diagnostics = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
        let errors = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{diagnostics:#?}");
        assert_eq!(
            errors[0].code,
            DiagnosticCode::Type(TypeDiagnosticCode::TraitBoundUnsatisfied)
        );
        for bound in ["Number", "Switch"] {
            assert!(
                errors[0]
                    .secondary
                    .iter()
                    .any(|s| s.message.as_deref().is_some_and(|m| m.contains(bound))),
                "{errors:#?}"
            );
        }
    }
}

#[test]
fn function_values_select_the_same_trait_overload_as_direct_calls() {
    for spelling in ["@read<i32>", "@read"] {
        for src in programs(&format!(
            r"let f %fn i32 i32 {spelling}
    f 31"
        )) {
            assert_eq!(run_main_i32(&src), 31, "{src}");
        }
    }
}

#[test]
fn bounds_distinguish_function_values_with_identical_types() {
    for spelling in ["@read<i32>", "@read"] {
        for src in programs(&format!(
            r"let f %fn i32 i32 {spelling}
    f 31"
        )) {
            let pure = src.replace("%impure fn", "%fn");
            assert_eq!(run_main_i32(&pure), 31, "{pure}");
        }
    }
}

#[test]
fn explicit_arguments_can_select_a_function_value_before_the_first_call() {
    for src in programs(
        r"let f @read<i32>
    f 31",
    ) {
        assert_eq!(run_main_i32(&src), 31, "{src}");
    }
}

#[test]
fn a_function_value_reports_which_traits_are_missing() {
    for expr in [
        "let f %fn str i32 @read",
        "let f @read<str>",
        "let f %fn str i32 @read<str>",
    ] {
        for src in programs(&format!("{expr}\n    1")) {
            let pure = src.replace("%impure fn", "%fn");
            let diagnostics = diagnostics_for_src_with_target(&pure, CompileTarget::Wasm);
            let errors = diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{diagnostics:#?}");
            assert_eq!(
                errors[0].code,
                DiagnosticCode::Type(TypeDiagnosticCode::TraitBoundUnsatisfied),
                "{errors:#?}"
            );
            for bound in ["Number", "Switch"] {
                assert!(
                    errors[0]
                        .secondary
                        .iter()
                        .any(|s| s.message.as_deref().is_some_and(|m| m.contains(bound))),
                    "{errors:#?}"
                );
            }
        }
    }
}

#[test]
fn too_many_type_arguments_do_not_hide_a_known_function() {
    for expr in ["read<i32, bool> 1", "let f @read<i32, bool>\n    0"] {
        for src in programs(expr) {
            let diagnostics = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
            let errors = diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{diagnostics:#?}");
            assert_eq!(
                errors[0].code,
                DiagnosticCode::Type(TypeDiagnosticCode::OverloadTypeArgsMismatch),
                "{errors:#?}"
            );
            assert!(
                errors[0].message.contains("expected 1, found 2"),
                "{errors:#?}"
            );
            assert_eq!(errors[0].secondary.len(), 2);
        }
    }
}

#[test]
fn one_visible_definition_still_reports_only_the_type_argument_count() {
    for src in programs("let f @read<i32, bool>\n    0") {
        let src = src.replace(
            r"fn read <.T: Switch> %impure fn .T i32 \x: Switch::value x",
            "",
        );
        let diagnostics = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
        let errors = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{diagnostics:#?}");
        assert_eq!(
            errors[0].code,
            DiagnosticCode::Type(TypeDiagnosticCode::OverloadTypeArgsMismatch),
            "{errors:#?}"
        );
    }
}

#[test]
fn identical_function_types_with_distinct_satisfied_bounds_remain_ambiguous() {
    for call in [
        "read 32",
        "read<i32> 32",
        "32 |> read",
        "keep read<i32> 32",
        "let f @read<i32>\n    0",
        "let f %fn i32 i32 @read\n    0",
    ] {
        for src in programs(call) {
            let src = src.replace("%impure fn", "%fn").replace(
                "fn keep ",
                "impl Switch for i32:\n    fn value %fn i32 i32 \\_: 29\n\nfn keep ",
            );
            let diagnostics = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
            let errors = diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{call}: {diagnostics:#?}");
            assert_eq!(
                errors[0].code,
                DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous),
                "{call}: {errors:#?}"
            );
            for bound in ["Number", "Switch"] {
                let label = errors[0]
                    .secondary
                    .iter()
                    .find(|l| l.message.as_deref().is_some_and(|m| m.contains(bound)))
                    .unwrap_or_else(|| panic!("{call}: {errors:#?}"));
                assert_eq!(
                    label.span.start as usize,
                    src.find(&format!("read <.T: {bound}>")).unwrap()
                );
            }
        }
    }
}

#[test]
fn callbacks_respect_bounds_inferred_from_the_later_argument() {
    for signature in [
        r"fn apply %fn fn i32 i32 fn i32 i32 \f\x: f x",
        r"fn apply <.T> %fn fn .T i32 fn .T i32 \f\x: f x",
    ] {
        for spelling in ["read", "read<i32>", "@read", "@read<i32>"] {
            for src in programs(&format!("apply {spelling} 31")) {
                let src = src
                    .replace("%impure fn", "%fn")
                    .replace("fn main ", &format!("{signature}\nfn main "));
                assert_eq!(run_main_i32(&src), 31, "{src}");
            }
        }
    }
}

fn callback_programs(call: &str) -> [String; 2] {
    let copy = r"fn select <.T: Copy> %fn &Bucket .T fn fn .T bool i32 \_\_: 1";
    let borrow = r"fn select <.T> %fn &Bucket .T fn fn &.T bool i32 \_\_: 2";
    [(copy, borrow), (borrow, copy)].map(|(first, second)| {
        format!(
            r#"
#entry main
#target core
#no_prelude
#import "core/traits/copy" as *

struct Item:
    rank %i32

struct Bucket<.T>:
    item %.T

{first}
{second}

fn valid %fn Item bool \_: false
fn valid %fn &Item bool \_: true

fn main %fn void i32 \void:
    let bucket %Bucket Item Bucket (Item 0)
    {call}
"#
        )
    })
}

#[test]
fn outer_trait_bounds_select_borrowed_callbacks() {
    for call in [
        "select &bucket @valid",
        "select &bucket valid",
        "select<Item> &bucket @valid",
        "select<Item> &bucket valid",
        "&bucket |> select @valid",
        "&bucket |> select<Item> @valid",
    ] {
        for src in callback_programs(call) {
            assert_eq!(run_main_i32(&src), 2, "{src}");
        }
    }
}

#[test]
fn outer_trait_bound_failure_refers_to_the_outer_call() {
    for call in ["select &bucket @valid", "select<Item> &bucket @valid"] {
        for src in callback_programs(call) {
            let src = src.replace(r"fn valid %fn &Item bool \_: true", "");
            let diagnostics = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
            let errors = diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{src}\n{diagnostics:#?}");
            assert_eq!(
                errors[0].code,
                DiagnosticCode::Type(TypeDiagnosticCode::TraitBoundUnsatisfied),
                "{src}\n{errors:#?}"
            );
        }
    }
}

#[test]
fn outer_trait_bounds_keep_both_callbacks_when_the_argument_is_copy() {
    for call in ["select &bucket @valid", "select<i32> &bucket @valid"] {
        for src in callback_programs(call) {
            let src = src
                .replace("struct Item:\n    rank %i32", "")
                .replace("(Item 0)", "0")
                .replace("Item", "i32");
            let diagnostics = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
            let errors = diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{src}\n{diagnostics:#?}");
            assert_eq!(
                errors[0].code,
                DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous),
                "{src}\n{errors:#?}"
            );
        }
    }
}

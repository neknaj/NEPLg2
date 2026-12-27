use super::*;
use nepl_core::ast::Effect;
use nepl_core::types::TypeCtx;

const INT: &str = r"fn id %fn i32 i32 \x: x";
const BOOL: &str = r"fn id %fn bool bool \x: x";

fn program(a: &str, b: &str, extra: &str, body: &str) -> String {
    format!(
        r#"#entry main
#target wasm
#indent 4
#no_prelude

{a}
{b}
fn consume %fn fn i32 i32 i32 \f: f 9
{extra}
fn main %fn void i32 \void:
    {body}
"#
    )
}

#[test]
fn function_types_match_effects_even_inside_a_tuple() {
    let mut ctx = TypeCtx::new();
    let int = ctx.i32();
    let pure = ctx.function(vec![], vec![int], int, Effect::Pure);
    let impure = ctx.function(vec![], vec![int], int, Effect::Impure);
    let pure_tuple = ctx.tuple(vec![pure]);
    let impure_tuple = ctx.tuple(vec![impure]);
    for (left, right) in [(pure, impure), (pure_tuple, impure_tuple)] {
        assert!(ctx.type_pattern_matches(left, left));
        assert!(!ctx.type_pattern_matches(left, right));
        assert!(!ctx.type_pattern_matches(right, left));
        assert!(ctx.unify(left, right).is_err());
    }
}

#[test]
fn callback_resolution_uses_the_entire_call_in_either_declaration_order() {
    let extra = r"fn relay <.T> %fn fn .T .T fn .T .T \f\x: f x
fn compose <.T> %fn fn .T .T fn fn .T .T fn .T .T \f\g\x: f g x";
    for (a, b) in [(INT, BOOL), (BOOL, INT)] {
        for (body, result) in [
            ("consume @id", 9),
            ("consume id", 9),
            ("@id |> consume", 9),
            ("relay @id 8", 8),
            ("compose @id @id 7", 7),
            ("let f %fn i32 . @id\n    f 6", 6),
            ("let p %fn . bool @id\n    if p true 5 0", 5),
        ] {
            assert_eq!(run_main_i32(&program(a, b, extra, body)), result, "{body}");
        }
    }
}

#[test]
fn producer_is_applied_when_only_its_result_matches_the_callback() {
    let extra = r"fn select %fn bool (fn i32 i32) \_: @id
fn pass %fn (fn i32 i32) (fn i32 i32) \f: @f
fn get %fn void (fn i32 i32) \void: @id";
    for body in [
        "consume select true",
        "consume pass @id",
        "consume get",
        "consume (pass @id)",
        "@id |> pass |> consume",
    ] {
        assert_eq!(run_main_i32(&program(INT, BOOL, extra, body)), 9, "{body}");
    }
}

#[test]
fn concrete_reference_has_the_same_priority_as_a_direct_call() {
    let specialized = r"fn id %fn i32 i32 \_: 6";
    let generic = r"fn id <.T> %fn .T .T \x: x";
    for (a, b) in [(specialized, generic), (generic, specialized)] {
        for body in ["id 9", "consume @id", "let f %fn i32 i32 @id\n    f 9"] {
            assert_eq!(run_main_i32(&program(a, b, "", body)), 6, "{body}");
        }
    }
}

#[test]
fn callback_effect_is_independent_of_the_callers_effect() {
    let impure = r"fn id %impure fn i32 i32 \_: 5";
    let take_impure = r"fn observe %impure fn impure fn i32 i32 i32 \f: f 9";
    for (a, b) in [(INT, impure), (impure, INT)] {
        for (body, result) in [("consume @id", 9), ("observe @id", 5)] {
            let src = program(a, b, take_impure, body).replace("fn main %fn", "fn main %impure fn");
            assert_eq!(run_main_i32(&src), result, "{body}");
        }
    }
}

#[test]
fn missing_context_reports_only_the_reference_and_lists_both_candidates() {
    let extra = r"fn ignore <.T> %fn fn .T .T i32 \_: 0";
    for body in [
        "let f @id\n    f 7",
        "let f @id\n    consume @f",
        "let f %fn . . @id\n    f 7",
        "ignore @id",
    ] {
        let src = program(INT, BOOL, extra, body);
        let diagnostics = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
        let errors = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{body}: {diagnostics:?}");
        let err = errors[0];
        assert_eq!(
            err.code,
            DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)
        );
        let span = err.primary.span;
        assert_eq!(&src[span.start as usize..span.end as usize], "id");
        assert_eq!(err.secondary.len(), 2);
        assert!(!err.helps.is_empty());
    }
}

#[test]
fn invalid_reference_does_not_hide_an_independent_error() {
    let src = program(
        INT,
        BOOL,
        "",
        "let x 1\n    let y %i32 true\n    consume @x",
    );
    let errors = diagnostics_for_src_with_target(&src, CompileTarget::Wasm)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect::<Vec<_>>();
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors.iter().any(|d| d.code
        == DiagnosticCode::Type(TypeDiagnosticCode::FunctionRefRequiresCallable)
        && d.message.contains("i32")));
    assert!(errors.iter().any(|d| d.message.contains("bool")));
}

#[test]
fn generic_function_value_keeps_its_definition_and_arguments_across_both_passes() {
    use nepl_core::hir::{HirBody, HirExprKind};
    use nepl_core::monomorphize::monomorphize;
    let source = r#"#entry main
#target core
#no_prelude
fn key <.T> %fn .T .T \item: item
fn main %fn void i32 \void:
    let call %fn i32 i32 @key
    key (call 42)
"#;
    let mut checked = typecheck_src_with_target(source, CompileTarget::Wasm);
    let mut module = checked.module.take().unwrap();
    let mut previous = None;
    for _ in 0..2 {
        let result = monomorphize(&mut checked.types, module);
        assert!(result.unresolved_trait_calls.is_empty());
        module = result.module;
        let mut keys = module.functions.iter().filter(|f| f.origin_name == "key");
        let key = keys.next().unwrap();
        assert!(keys.next().is_none());
        let main = module
            .functions
            .iter()
            .find(|f| f.origin_name == "main")
            .unwrap();
        let HirBody::Block(block) = &main.body else {
            panic!("expected a function body")
        };
        let HirExprKind::Let { value, .. } = &block.lines[0].expr.kind else {
            panic!("expected a binding")
        };
        let HirExprKind::FnValue(identity) = &value.kind else {
            panic!("expected a function value")
        };
        assert_eq!(identity.symbol(), key.name);
        assert!(identity.def_id.is_some());
        assert_eq!(identity.type_args, [checked.types.i32()]);
        assert_eq!(identity.effect, Effect::Pure);
        if let Some(first) = previous.replace(identity.clone()) {
            assert_eq!(*identity, first);
        }
    }
    assert_eq!(run_main_i32(source), 42);
}

#[test]
fn inferred_and_explicit_function_values_share_the_direct_instantiation_in_either_order() {
    for spelling in ["@key", "@key<i32>"] {
        for call in [
            "subtract (saved 57) (key 15)",
            "subtract (key 57) (saved 15)",
        ] {
            let source = format!(
                r#"#entry main
#target core
#no_prelude
fn key <.T> %fn .T .T \item: item
fn subtract %fn i32 fn i32 i32 \a\b:
    #wasm:
        local.get $a
        local.get $b
        i32.sub
fn main %fn void i32 \void:
    let saved %fn i32 i32 {spelling}
    {call}
"#
            );
            assert_eq!(run_main_i32(&source), 42);
        }
    }
}

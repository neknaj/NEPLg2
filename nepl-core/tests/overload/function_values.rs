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
fn a_generic_result_ascription_selects_the_named_or_local_function_argument() {
    let extra = r"fn keep <.T> %fn .T .T \x: x
fn make %fn i32 fn i32 i32 \_: @id";
    for other in [
        r"fn id %fn i32 bool \_: true",
        r"fn id %fn bool fn i32 i32 \flag\x: if flag x 9",
    ] {
        for (a, b) in [(INT, other), (other, INT)] {
            for body in [
                "let f %fn i32 i32 keep id\n    f 5",
                "let f %fn i32 i32 id\n    let g %fn i32 i32 keep f\n    g 5",
                "let f %fn i32 i32 keep keep id\n    f 5",
                "let f %fn i32 i32 keep make 0\n    f 5",
                "let f %fn i32 i32 id\n    keep f 5",
            ] {
                assert_eq!(run_main_i32(&program(a, b, extra, body)), 5, "{body}");
            }
        }
    }
}

#[test]
fn a_generic_result_ascription_reports_unresolved_candidates_at_the_reference() {
    let extra = r"fn keep <.T> %fn .T .T \x: x";
    for (target, code) in [
        ("fn . .", TypeDiagnosticCode::OverloadAmbiguous),
        ("fn bool i32", TypeDiagnosticCode::OverloadNoMatch),
    ] {
        let body = format!("let f %{target} keep id\n    0");
        let src = program(INT, BOOL, extra, &body);
        let errors = diagnostics_for_src_with_target(&src, CompileTarget::Wasm)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{body}: {errors:?}");
        assert_eq!(errors[0].code, DiagnosticCode::Type(code), "{body}");
        let span = errors[0].primary.span;
        assert_eq!(&src[span.start as usize..span.end as usize], "id");
    }
}

#[test]
fn producer_is_applied_when_only_its_result_matches_the_callback() {
    let extra = r"fn select %fn bool fn i32 i32 \_: @id
fn pass %fn fn i32 i32 fn i32 i32 \f: @f
fn get %fn void fn i32 i32 \void: @id";
    for body in [
        "consume select true",
        "consume pass @id",
        "consume get",
        "let f pass @id\n    consume f",
        "@id |> pass |> consume",
    ] {
        assert_eq!(run_main_i32(&program(INT, BOOL, extra, body)), 9, "{body}");
    }
}

const PRODUCERS: &str = r"fn select %fn i32 fn i32 i32 \_: @id
fn get %fn void fn i32 i32 \void: @id
fn pass %fn i32 i32 \x: x";

#[test]
fn result_expectations_apply_after_the_returned_function_consumes_its_arguments() {
    for (a, b) in [(INT, BOOL), (BOOL, INT)] {
        for (body, result) in [
            ("get 1", 1),
            ("let f get\n    f 2", 2),
            ("select 0 3", 3),
            ("let f select 0\n    f 4", 4),
            ("pass get 5", 5),
            ("pass select 0 6", 6),
            ("get 7 |> pass", 7),
            ("let n %i32 select 0 8\n    n", 8),
            ("consume get", 9),
            ("consume select 0", 9),
        ] {
            assert_eq!(run_main_i32(&program(a, b, PRODUCERS, body)), result, "{body}");
        }
    }
}

#[test]
fn overloaded_producers_distinguish_immediate_calls_from_callbacks() {
    let first = r"fn select %fn i32 fn i32 i32 \_: @id";
    let second = r"fn select %fn bool fn i32 i32 \_: @id";
    let extra = r"fn id %fn i32 i32 \x: x
fn apply %fn fn i32 i32 fn i32 i32 \f\x: f x";
    for (a, b) in [(first, second), (second, first)] {
        for (body, result) in [
            ("select true 1", 1),
            ("id select true 2", 2),
            ("apply select true 3", 3),
            ("apply select 0 4", 4),
            ("id select 0 5", 5),
            ("select true 6 |> id", 6),
            ("consume select true", 9),
            ("let f select true\n    f 7", 7),
        ] {
            assert_eq!(run_main_i32(&program(a, b, extra, body)), result, "{body}");
        }
    }
}

#[test]
fn returned_function_diagnostics_point_to_the_failed_constraint() {
    for (body, code, marked) in [
        ("get true", TypeDiagnosticCode::ArgumentMismatch, "true"),
        ("select 0 false", TypeDiagnosticCode::ArgumentMismatch, "false"),
        ("get 2 3", TypeDiagnosticCode::StackExtraValues, "3"),
        ("get", TypeDiagnosticCode::AnnotationMismatch, "get"),
        ("pass get", TypeDiagnosticCode::AnnotationMismatch, "get"),
        (
            "let n %bool get 2\n    0",
            TypeDiagnosticCode::AnnotationMismatch,
            "%bool",
        ),
    ] {
        let src = program(INT, BOOL, PRODUCERS, body);
        let errors = diagnostics_for_src_with_target(&src, CompileTarget::Wasm)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{body}: {errors:?}");
        assert_eq!(errors[0].code, DiagnosticCode::Type(code), "{body}");
        let span = errors[0].primary.span;
        assert_eq!(span.start as usize, src.rfind(marked).unwrap(), "{body}");
        assert_eq!(&src[span.start as usize..span.end as usize], marked);
    }
}

#[test]
fn incomplete_callback_calls_and_mismatched_function_values_have_one_diagnostic() {
    let extra = r"fn select %fn i32 fn i32 i32 \_: @id
fn test_input %fn fn bool bool i32 \_: 1";
    for (body, code, marked) in [
        ("let f select 0\n    f |> id", TypeDiagnosticCode::ArgumentArityMismatch, "f"),
        ("let f select 0\n    id f", TypeDiagnosticCode::ArgumentArityMismatch, "f"),
        ("@id |> test_input", TypeDiagnosticCode::OverloadNoMatch, "id"),
        ("test_input @id", TypeDiagnosticCode::OverloadNoMatch, "id"),
    ] {
        let src = program(INT, "", extra, body);
        let errors = diagnostics_for_src_with_target(&src, CompileTarget::Wasm)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{body}: {errors:?}");
        assert_eq!(errors[0].code, DiagnosticCode::Type(code), "{body}");
        let span = errors[0].primary.span;
        assert_eq!(&src[span.start as usize..span.end as usize], marked);
        assert_eq!(span.start as usize, src.rfind(marked).unwrap());
    }
}

#[test]
fn parameter_count_separates_arguments_from_returned_functions() {
    let extra = r"fn pair %fn i32 fn i32 i32 \x\y: x
fn pair_value %fn i32 fn i32 fn i32 i32 \_: @pair
fn select_two %fn i32 fn i32 fn i32 i32 \_\_: @id
fn choose %fn bool fn i32 i32 \up: if up @id @id
fn relay <.T> %fn fn .T .T fn .T .T \f: @f";
    for (body, result) in [
        ("let f pair_value 0\n    f 11 0", 11),
        ("let f select_two 0 1\n    f 12", 12),
        ("let f choose true\n    f 13", 13),
        ("let f relay @id\n    f 14", 14),
        ("fn pick %fn i32 fn i32 i32 \\_: @id\n    pick 0 15", 15),
    ] {
        assert_eq!(run_main_i32(&program(INT, "", extra, body)), result, "{body}");
    }
}

#[test]
fn a_parameter_requires_a_corresponding_argument_type() {
    for decl in [
        r"fn bad %fn i32 i32 \x\y: x",
        r"fn bad %fn void i32 \x: x",
    ] {
        let src = program(INT, "", decl, "0");
        let errors = diagnostics_for_src_with_target(&src, CompileTarget::Wasm)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{decl}: {errors:?}");
        let span = errors[0].primary.span;
        assert_eq!(&src[span.start as usize..span.end as usize], "bad");
        assert_eq!(
            errors[0].code,
            DiagnosticCode::Type(TypeDiagnosticCode::ArgumentArityMismatch)
        );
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
fn discarded_function_values_keep_the_definition_selected_at_the_reference() {
    use nepl_core::hir::{HirBody, HirExprKind};

    let source = r#"#entry main
#target core
#no_prelude

fn first %fn i32 fn i32 i32 \a\b: a
fn last %fn i32 fn i32 i32 \a\b: b
fn identity <.T> %fn .T .T \x: x
fn alternate @first;
fn value %fn void i32 \void: 17

fn select %fn bool fn i32 fn i32 i32 \flag:
    if flag:
        then:
            first;
            @first
        else:
            last
            @last

fn main %fn void i32 \void:
    alternate;
    identity<i32>
    let f select false
    f 11 value
"#;
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let checked = typecheck_src_with_target(source, target);
        let module = checked.module.unwrap();
        let main = module.functions.iter().find(|f| f.origin_name == "main").unwrap();
        let HirBody::Block(block) = &main.body else {
            panic!("expected a function body")
        };
        for (line, name) in block.lines[..2].iter().zip(["first", "identity"]) {
            assert!(line.drop_result);
            let HirExprKind::FnValue(value) = &line.expr.kind else {
                panic!("expected a function reference to {name}")
            };
            let selected = module.functions.iter().find(|f| f.origin_name == name).unwrap();
            assert!(value.def_id.is_some());
            assert_eq!(value.symbol(), selected.name);
        }
    }
    assert_eq!(run_main_i32(source), 17);
    let loaded = Loader::new(stdlib_root())
        .load_inline(PathBuf::from("discarded.nepl"), source.to_owned())
        .expect("load");
    nepl_core::codegen_llvm::emit_ll_from_module(&loaded.module).expect("emit LLVM IR");
}

#[test]
fn missing_context_reports_only_the_reference_and_lists_both_candidates() {
    let extra = r"fn ignore <.T> %fn fn .T .T i32 \_: 0";
    for body in [
        "let f @id\n    f 7",
        "let f @id\n    consume @f",
        "let f %fn . . @id\n    f 7",
        "ignore @id",
        "id;\n    0",
        "let f id\n    f 7",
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
    key call 42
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
            "subtract saved 57 key 15",
            "subtract key 57 saved 15",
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

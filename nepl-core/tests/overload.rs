mod harness;
#[path = "overload/ascriptions.rs"]
mod ascriptions;
#[path = "overload/lambda_results.rs"]
mod lambda_results;
#[path = "overload/match_results.rs"]
mod match_results;
#[path = "overload/diagnostic.rs"]
mod diagnostic;
#[path = "overload/function_boundaries.rs"]
mod function_boundaries;
#[path = "overload/function_values.rs"]
mod function_values;
#[path = "overload/nested_arguments.rs"]
mod nested_arguments;
#[path = "overload/following_arguments.rs"]
mod following_arguments;
#[path = "overload/prefix_arity.rs"]
mod prefix_arity;
#[path = "overload/pipe_chain.rs"]
mod pipe_chain;
#[path = "overload/scalar_definitions.rs"]
mod scalar_definitions;
#[path = "overload/trait_arguments.rs"]
mod trait_arguments;
use harness::run_main_i32;
use nepl_core::diagnostic::Severity;
use nepl_core::diagnostic_codes::{DiagnosticCode, TypeDiagnosticCode};
use nepl_core::loader::Loader;
use nepl_core::typecheck;
use nepl_core::BuildProfile;
use nepl_core::CompileTarget;
use std::path::PathBuf;

fn stdlib_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("stdlib")
}

fn typecheck_src_with_target(src: &str, target: CompileTarget) -> typecheck::TypeCheckResult {
    let mut loader = Loader::new(stdlib_root());
    let loaded = loader
        .load_inline(PathBuf::from("overload_regression.nepl"), src.to_string())
        .expect("load");
    let checked = typecheck::typecheck(
        &loaded.module,
        target,
        BuildProfile::Debug,
        Some(&loaded.source_map),
    );
    if checked
        .diagnostics
        .iter()
        .any(|d| matches!(d.severity, Severity::Error))
    {
        panic!("typecheck failure: {:?}", checked.diagnostics);
    }
    checked
}

fn diagnostics_for_src_with_target(
    src: &str,
    target: CompileTarget,
) -> Vec<nepl_core::diagnostic::Diagnostic> {
    let mut loader = Loader::new(stdlib_root());
    let loaded = loader
        .load_inline(PathBuf::from("overload_regression.nepl"), src.to_string())
        .expect("load");
    typecheck::typecheck(
        &loaded.module,
        target,
        BuildProfile::Debug,
        Some(&loaded.source_map),
    )
    .diagnostics
}

// 引数の個数が異なる場合は、短い候補の末尾までに引数型で区別できる必要がある。
// 同じ個数の候補は引数型と期待される戻り値型を照合する。

fn nested_overload_source(consumer: &str, expression: &str, result: &str) -> String {
    format!(
        r#"
#entry main
#indent 4
#target wasm
#no_prelude

fn read %fn i32 i32 \x: 41
fn read %fn i32 bool \x: false
{consumer}

fn main %fn void i32 \void:
    let v {expression}
    {result}
"#
    )
}

#[test]
fn nested_overload_uses_consumer_input_without_ascription() {
    for expression in ["take read 1", "read 1 |> take", "1 |> read |> take"] {
        let src = nested_overload_source(r"fn take %fn i32 i32 \x: x", expression, "v");
        assert_eq!(run_main_i32(&src), 41, "{expression}");
    }
}

#[test]
fn nested_overload_filters_consumers_by_result_in_either_order() {
    let int = r"fn take %fn i32 i32 \x: x";
    let boolean = r"fn take %fn bool bool \x: x";
    for consumer in [format!("{int}\n{boolean}"), format!("{boolean}\n{int}")] {
        for (expression, result, expected) in [
            ("%i32 take read 1", "v", 41),
            ("%i32 read 1 |> take", "v", 41),
            ("%bool take read 1", "if v 0 1", 1),
            ("%bool read 1 |> take", "if v 0 1", 1),
        ] {
            let src = nested_overload_source(&consumer, expression, result);
            assert_eq!(run_main_i32(&src), expected, "{expression}");
        }
    }
}

#[test]
fn nested_overload_reports_ambiguity_when_consumers_disagree() {
    let consumer = r"fn take %fn i32 i32 \x: x
fn take %fn bool i32 \x: 0";
    for expression in [
        "take read 1",
        "read 1 |> take",
        "%i32 take read 1",
        "%i32 read 1 |> take",
    ] {
        let src = nested_overload_source(consumer, expression, "v");
        let diagnostics = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
        let errors = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{expression}: {diagnostics:?}");
        let error = errors[0];
        assert_eq!(
            error.code,
            DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)
        );
        let span = error.primary.span;
        assert_eq!(&src[span.start as usize..span.end as usize], "read");
        assert!(error.message.contains("2 definitions of `read`"));
        assert!(error
            .helps
            .iter()
            .any(|h| h.contains("result of `read`") && h.contains("`%bool`") && h.contains("`%i32`")));
        assert_eq!(error.secondary.len(), 2, "{diagnostics:?}");
        for label in &error.secondary {
            assert_eq!(
                &src[label.span.start as usize..label.span.end as usize],
                "read"
            );
        }
    }
}

#[test]
fn rejected_call_does_not_hide_an_independent_error() {
    let src = nested_overload_source("", "%i32 read true\n    let other missing 1", "v");
    let diagnostics = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect::<Vec<_>>();
    assert_eq!(errors.len(), 2, "{diagnostics:?}");
    let rejected = errors
        .iter()
        .find(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch))
        .expect("expected a rejected call");
    assert!(rejected.message.contains("`read`"));
    assert!(rejected.notes.iter().any(|n| n.contains("`bool`")));
    assert!(
        rejected.secondary.iter().any(|l| l
            .message
            .as_deref()
            .is_some_and(|m| m.contains("must return `i32`")))
            || rejected
                .notes
                .iter()
                .any(|n| n.contains("must return `i32`")),
        "{diagnostics:?}"
    );
    assert!(errors.iter().any(|d| {
        let span = d.primary.span;
        &src[span.start as usize..span.end as usize] == "missing"
    }));
}

#[test]
fn ambiguous_call_labels_only_surviving_declarations() {
    let src = nested_overload_source(r#"fn read %fn bool str \x: """#, "read 1", "0");
    let diagnostics = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
    let error = diagnostics
        .iter()
        .find(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous))
        .expect("expected ambiguity");
    assert_eq!(error.secondary.len(), 2, "{diagnostics:?}");
    assert!(error
        .secondary
        .iter()
        .all(|label| !label.message.as_deref().unwrap().contains("str")));
}

#[test]
fn nested_overload_preserves_selected_calls_in_typed_hir() {
    use nepl_core::ast::Effect;
    use nepl_core::hir::{FuncRef, HirBody, HirExprKind};

    let src = r#"
#entry main
#target wasm
#no_prelude
fn read %fn i32 bool \x: false
fn read %fn i32 i32 \x: 41
fn keep <.T> %fn .T .T \x: x
fn main %fn void i32 \void:
    let a %i32 keep read 1
    let b %i32 read 1 |> keep
    b
"#;
    let checked = typecheck_src_with_target(src, CompileTarget::Wasm);
    let module = checked.module.expect("typed module");
    let main = module
        .functions
        .iter()
        .find(|f| f.origin_name == "main")
        .unwrap();
    let HirBody::Block(block) = &main.body else {
        panic!("expected main block");
    };
    let i32_ty = checked.types.i32();
    let mut calls = Vec::new();
    for line in &block.lines[..2] {
        let HirExprKind::Let { value, .. } = &line.expr.kind else {
            panic!("expected let binding");
        };
        let mut expr = value.as_ref();
        for (name, expected_args) in [("keep", vec![i32_ty]), ("read", vec![])] {
            let HirExprKind::Call { callee, args } = &expr.kind else {
                panic!("expected {name} call, got {expr:?}");
            };
            let FuncRef::User(symbol, type_args, def_id) = callee else {
                panic!("expected user function");
            };
            let definition = module.functions.iter().find(|f| f.name == *symbol).unwrap();
            assert_eq!(definition.origin_name, name);
            assert_eq!(definition.effect, Effect::Pure);
            assert_eq!(type_args, &expected_args);
            assert!(checked.types.same_type(expr.ty, i32_ty));
            assert_eq!(args.len(), 1);
            assert!(checked.types.same_type(args[0].ty, i32_ty));
            calls.push((symbol, def_id));
            expr = &args[0];
        }
    }
    assert_eq!(calls[..2], calls[2..]);
}

#[test]
fn test_overload_cast_like() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

// val_cast: Same name, same input type, different return type.
// Case 1: i32 -> i32 (identity)
fn val_cast %fn i32 i32 \v:
    v

// Case 2: i32 -> bool (non-zero check)
fn val_cast %fn i32 bool \v:
    ne v 0

fn main %impure fn void i32 \void:
    let v %i32 10
    
    // Use type annotation on variable to select overload
    let res_i32 %i32 val_cast v
    let res_bool %bool val_cast v
    
    // res_i32 should be 10, res_bool should be true
    if:
        res_bool
        then res_i32
        else 0
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 10);
}

#[test]
fn test_overload_print_like() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

// my_print: Same name, different input types.
// Case 1: i32 -> i32 (returns 1 to signal "printed i32")
fn my_print %fn i32 i32 \v:
    1

// Case 2: bool -> i32 (returns 2 to signal "printed bool")
fn my_print %fn bool i32 \v:
    2

fn main %impure fn void i32 \void:
    let s1 %i32 my_print 100
    let s2 %i32 my_print true
    
    add s1 s2
"#;
    // 1 + 2 = 3
    let v = run_main_i32(src);
    assert_eq!(v, 3);
}

#[test]
fn test_explicit_type_annotation_prefix() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

// magic: Same input, different return types
fn magic %fn i32 i32 \v:
    add v 1

fn magic %fn i32 bool \v:
    true

fn main %impure fn void i32 \void:
    // 式全体の期待型で、引数型が等しいオーバーロードを選択する。
    // 同じ型の注釈を重ねた場合も選択結果を維持する。
    
    // `%i32` は結果型が `i32` の定義を選択する。
    let v1 %i32 %i32 magic 10
    
    // `%bool` は結果型が `bool` の定義を選択する。
    let v2 %bool %bool magic 10
    
    if:
        v2
        then v1
        else 0
"#;
    // 10 + 1 = 11, and v2 is true
    let v = run_main_i32(src);
    assert_eq!(v, 11);
}

#[test]
fn unannotated_result_overload_reports_typed_ambiguity_reason() {
    let src = r#"
#entry main
#indent 4
#target wasm
#no_prelude

fn magic %fn i32 i32 \v:
    v

fn magic %fn i32 bool \v:
    true

fn main %fn void i32 \void:
    let v magic 10
    0
"#;
    let diagnostics = diagnostics_for_src_with_target(src, CompileTarget::Wasm);
    let error = diagnostics
        .iter()
        .find(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous))
        .expect("expected ambiguity");
    assert!(
        error.message.contains("2 definitions of `magic`"),
        "{diagnostics:?}"
    );
    let labels = error
        .secondary
        .iter()
        .filter_map(|l| l.message.as_deref())
        .collect::<Vec<_>>();
    assert!(labels
        .iter()
        .any(|label| label.contains("magic %fn i32 bool")));
    assert!(labels
        .iter()
        .any(|label| label.contains("magic %fn i32 i32")));
    assert!(!error.message.contains("specificity"));
}

#[test]
fn overload_expected_result_variable_keeps_numeric_candidates() {
    let src = r#"
#entry main
#indent 4
#import "core/math" as *

fn main %fn void i32 \void:
    if:
        true
        then mul 2 3
        else 0
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 6);
}

#[test]
fn grouped_argument_overload_uses_later_items_before_reduction() {
    let src = r#"
#entry main
#indent 4
#no_prelude

struct S:
    tag %unit

fn f %fn i32 i32 \_n:
    1

fn f %fn S i32 \_s:
    2

fn main %fn void i32 \void:
    let x %i32 f S
    x
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 2);
}

#[test]
fn unit_like_struct_constructor_is_a_value() {
    let src = r#"
#entry main
#indent 4
#no_prelude

struct A:
    tag %unit

fn use_a %fn A i32 \_a:
    1

fn main %fn void i32 \void:
    use_a A
"#;
    let v = run_main_i32(src);
    assert_eq!(v, 1);
}

#[test]
fn grouped_constructor_argument_can_flow_into_generic_new_call() {
    let src = r#"
#target wasm
#indent 4
#no_prelude
#import "core/result" as *
#import "alloc/diag/error" as *
#import "core/traits/hash" as *
#import "alloc/collections/hashmap" as *

fn main %impure fn void i32 \void:
    let hm %HashMap i32 i32 DefaultHash32 unwrap_ok new DefaultHash32
    free hm
    0
"#;
    typecheck_src_with_target(src, CompileTarget::Wasm);
}

#[test]
fn more_specific_get_overload_beats_generic_catchall() {
    let src = r#"
#target wasm
#indent 4
#no_prelude
#import "core/option" as *
#import "core/result" as *
#import "core/field" as *
#import "alloc/diag/error" as *
#import "core/traits/hash" as *
#import "alloc/collections/hashmap" as *

fn main %impure fn void i32 \void:
    let hm %HashMap i32 i32 DefaultHash32 unwrap_ok new DefaultHash32
    let got %i32 match get &hm 10:
        Option::Some v:
            v
        Option::None:
            0
    free hm
    got
"#;
    typecheck_src_with_target(src, CompileTarget::Wasm);
}

#[test]
fn annotated_let_prefers_specific_get_over_generic_field_get() {
    let src = r#"
#target wasm
#indent 4
#no_prelude
#import "core/option" as *
#import "core/result" as *
#import "alloc/diag/error" as *
#import "core/traits/hash" as *
#import "alloc/collections/hashmap" as *

fn must_hm %impure fn Result HashMap i32 i32 DefaultHash32 Diag HashMap i32 i32 DefaultHash32 \r:
    match r:
        Result::Ok hm:
            hm
        Result::Err _d:
            #intrinsic "unreachable"

fn main %impure fn void i32 \void:
    let hm %HashMap i32 i32 DefaultHash32 must_hm new DefaultHash32
    let got %Option i32 get &hm 10
    let out %i32 match got:
        Option::Some v:
            v
        Option::None:
            0
    free hm
    out
"#;
    typecheck_src_with_target(src, CompileTarget::Wasm);
}

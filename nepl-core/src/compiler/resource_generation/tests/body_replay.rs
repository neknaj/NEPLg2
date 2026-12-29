use super::*;
use crate::ast::{FnBody, Stmt};

mod retained;
mod root_edits;

const LIB: &str = "fn hidden %fn void i32 \\void: 1\n";

fn check(
    cache: &mut ResourceSummaryValueCache,
    source: &str,
    dependency: &str,
) -> Result<CompilationArtifact, CoreError> {
    compile_ast(
        cache, &sources(source, dependency), with_dependency(source, dependency),
        CompileOptions::default(), Some(5), None,
    )
}

#[test]
fn edited_body_must_not_overlap_the_declaration_in_a_separately_supplied_ast() {
    let mut ast = with_dependency(MAIN, LIB);
    let Some(Stmt::FnDef(f)) = ast.root.items.last_mut() else { unreachable!() };
    let FnBody::Parsed(body) = &mut f.body else { unreachable!() };
    body.span.start = f.name.span.start;
    let prepare = |cache: &mut ResourceSummaryValueCache, source: &str| {
        compile_ast(cache, &sources(source, LIB), ast.clone(), CompileOptions::default(), Some(5), None)
            .unwrap()
    };
    // 構文木の誤った本文範囲に、関数名の変更も含まれる。通常の検査結果を維持する。
    let mut cache = session();
    prepare(&mut cache, MAIN);
    let edited = MAIN.replace("fn main", "fn next");
    let actual = prepare(&mut cache, &edited);
    assert_eq!(actual.wasm, prepare(&mut session(), &edited).wasm);
    assert_eq!(cache.body_prefix_stats().reused_functions, 0);
    assert_eq!(cache.body_prefix_stats().retained_functions, 0);
}

#[test]
fn an_unregistered_or_truncated_input_does_not_establish_a_checked_body() {
    let mut absent = SourceMap::new();
    absent.add("/main.nepl", String::from(MAIN));
    for map in [absent, sources(MAIN, "fn hidden")] {
        let compile = |cache: &mut ResourceSummaryValueCache| {
            compile_ast(
                cache, &map, with_dependency(MAIN, LIB), CompileOptions::default(), Some(5), None,
            )
        };
        let mut cache = session();
        let expected = compile(&mut session());
        let _ = compile(&mut cache);
        match (compile(&mut cache), expected) {
            (Ok(actual), Ok(reference)) => assert_eq!(actual.wasm, reference.wasm),
            (Err(CoreError::Diagnostics(actual)), Err(CoreError::Diagnostics(reference))) => {
                assert_eq!(actual, reference);
            }
            _ => panic!("inconsistent handling of missing source ranges"),
        }
        assert_eq!(cache.body_prefix_stats().retained_functions, 0);
        assert_eq!(cache.body_prefix_stats().reused_functions, 0);
    }
}

#[test]
fn moving_a_later_definition_or_reordering_overloads_invalidates_the_prefix() {
    const OVERLOADS: &str = "fn pick %fn i32 i32 \\x: x\nfn pick %fn bool bool \\x: x\n";
    let original = alloc::format!("{MAIN}fn later %fn void i32 \\void: 1\n");
    let longer = original.replace(": 7", ": 12345");
    let mut cache = session();
    check(&mut cache, &original, OVERLOADS).unwrap();
    let compiled = check(&mut cache, &longer, OVERLOADS).unwrap();
    assert_eq!(compiled.wasm, check(&mut session(), &longer, OVERLOADS).unwrap().wasm);
    assert_eq!(cache.body_prefix_stats().stores, 2);
    // 依存先のテキスト、ファイル番号、公開面のハッシュを保ち、渡す定義順だけを変える。
    let mut reordered = with_dependency(&longer, OVERLOADS);
    reordered.root.items.swap(0, 1);
    let compile = |cache: &mut ResourceSummaryValueCache| {
        compile_ast(
            cache, &sources(&longer, OVERLOADS), reordered.clone(), CompileOptions::default(),
            Some(5), None,
        ).unwrap()
    };
    assert_eq!(compile(&mut cache).wasm, compile(&mut session()).wasm);
    assert_eq!(cache.body_prefix_stats().stores, 3);
    assert_eq!(cache.body_prefix_stats().reused_functions, 0);
}

#[test]
fn field_forwarding_can_change_with_the_same_signature_and_offsets() {
    let source = MAIN.replace("fn main", concat!(
        "fn project <.T,.I,.R> %fn .T fn .I .R \\obj\\idx:\n",
        "    #intrinsic \"get_field\" obj idx\n",
        "fn main",
    ));
    let edit = source.replace("obj idx", "idx obj");
    let mut cache = session();
    check(&mut cache, &source, LIB).unwrap();
    let second = check(&mut cache, &edit, LIB).unwrap();
    assert_eq!(second.wasm, check(&mut session(), &edit, LIB).unwrap().wasm);
    assert_eq!(cache.body_prefix_stats().stores, 2);
    assert_eq!(cache.body_prefix_stats().reused_functions, 0);
}

#[test]
fn changing_a_pure_body_to_an_impure_call_reports_the_current_diagnostic() {
    let source = MAIN.replace("fn main %fn void i32 \\void: 7", concat!(
        "fn local %fn void i32 \\void: 12345\n",
        "fn io_op %impure fn void i32 \\void: 1\n",
        "fn main %fn void i32 \\void: local",
    ));
    let mut cache = session();
    check(&mut cache, &source, LIB).unwrap();
    let edit = source.replace("12345", "io_op");
    let diagnostics = |cache: &mut ResourceSummaryValueCache| {
        let CoreError::Diagnostics(ds) = check(cache, &edit, LIB).unwrap_err() else {
            panic!("expected a diagnostic for an impure call");
        };
        ds
    };
    let actual = diagnostics(&mut cache);
    assert_eq!(actual, diagnostics(&mut session()));
    assert!(actual.iter().any(|d| matches!(
        d.code, crate::diagnostic_codes::DiagnosticCode::Effect(
            crate::diagnostic_codes::EffectDiagnosticCode::PureCallsImpure
        )
    )));
    // 依存先を復元した後の失敗も、次のコンパイルには引き継がない。
    let stats = cache.body_prefix_stats();
    assert_eq!((stats.reused_functions, stats.hits, stats.retained_functions), (1, 0, 0));
}

#[test]
fn dependency_text_permissions_target_profile_and_versions_are_independent_inputs() {
    let mut cache = session();
    let mut target = CompileTarget::Wasm;
    let mut profile = BuildProfile::Debug;
    let mut dependency = 5;
    let mut stdlib = 17;
    let mut map = sources(MAIN, LIB);
    let compile = |cache: &mut ResourceSummaryValueCache, map: &SourceMap, target, profile, dependency, stdlib| {
        compile_module_in_session(
            with_dependency(MAIN, LIB), Some(map),
            CompileOptions { target: Some(target), profile: Some(profile), ..Default::default() },
            CompilationArtifactOptions::default(),
            PublicInterfaceArtifactInputs::new(Some(dependency), None, &[]),
            ResourceSummaryProofArtifactCacheOptions {
                stdlib_content_hash: Some(stdlib),
                ..ResourceSummaryProofArtifactCacheOptions::none()
            },
            SessionCaches { resources: Some(cache), ..Default::default() },
        ).unwrap()
    };
    for step in 0..7 {
        match step {
            0 => {}
            1 => map = sources(MAIN, &alloc::format!("{LIB}// source only\n")),
            2 => {
                let mut caps = SourceCapabilities::none();
                caps.insert_use_site(SourceCapabilityUseSite::RawMemoryOperationBoundary {
                    operation: RawMemoryOp::Load,
                    span: SourceCapabilitySpan::from_span(Span::new(FileId(1), 0, 1)),
                });
                map.set_capabilities(FileId(1), caps);
            }
            3 => profile = BuildProfile::Release,
            4 => target = CompileTarget::Wasi,
            5 => dependency += 1,
            6 => stdlib += 1,
            _ => unreachable!(),
        }
        let result = compile(&mut cache, &map, target, profile, dependency, stdlib);
        let fresh = compile(&mut session(), &map, target, profile, dependency, stdlib);
        assert_eq!(result.wasm, fresh.wasm);
        assert_eq!(cache.body_prefix_stats().stores, step + 1);
        assert_eq!(cache.body_prefix_stats().reused_functions, 0);
    }
}

const CALLBACKS: &str = r"fn step %fn i32 i32 \x: x
pub fn choose %fn bool fn i32 i32 \_: @step
pub fn binary %fn bool fn i32 i32 \flag\x: if flag x 0
pub fn invoke %fn fn bool fn i32 i32 fn i32 i32 \g\x: g true x
";

#[test]
fn changing_the_callback_arity_rechecks_the_imported_indirect_call() {
    let source = r#"#entry main
#target core
#no_prelude
#import "./lib" as { invoke, choose as select, binary }
fn main %fn void i32 \void: invoke @select 42
"#;
    check_callback_edits(source, "@select", "@binary");
}

#[test]
fn changing_an_alias_target_rechecks_the_imported_indirect_call() {
    let source = r#"#entry main
#target core
#no_prelude
#import "./lib" as *
fn selected choose;
fn main %fn void i32 \void: invoke @selected 42
"#;
    check_callback_edits(source, "selected choose", "selected binary");
}

fn check_callback_edits(source: &str, before: &str, after: &str) {
    let edit = source.replace("42", "43");
    let binary = edit.replace(before, after);
    assert_ne!(edit, binary);
    assert_eq!(edit.len(), binary.len());
    let mut cache = session();
    for (input, stores, hits) in [
        (source, 1, 0),
        (edit.as_str(), 1, 1),
        (binary.as_str(), 2, 1),
        (source, 3, 1),
    ] {
        let current = check(&mut cache, input, CALLBACKS).unwrap();
        let fresh = check(&mut session(), input, CALLBACKS).unwrap();
        assert_eq!(current.wasm, fresh.wasm, "{input}");
        assert_eq!(current.wat_comments, fresh.wat_comments, "{input}");
        let stats = cache.body_prefix_stats();
        assert_eq!((stats.stores, stats.hits), (stores, hits), "{input}");
    }
}

#[test]
fn a_new_function_boundary_inside_the_root_body_only_keeps_dependency_bodies() {
    let source = r#"#entry main
#target core
#no_prelude
#import "./lib" as *
fn main %fn void i32 \void:
    let f %fn bool fn i32 i32 @binary
    f true 42
"#;
    let edit = source.replace("@binary", "@choose");
    let mut cache = session();
    let previous = check(&mut cache, source, CALLBACKS).unwrap();
    let current = check(&mut cache, &edit, CALLBACKS).unwrap();
    assert_eq!(current.wasm, check(&mut session(), &edit, CALLBACKS).unwrap().wasm);
    assert_ne!(current.wasm, previous.wasm);
    let stats = cache.body_prefix_stats();
    assert_eq!((stats.stores, stats.hits, stats.reused_functions), (1, 1, 4));
}

#[test]
fn excluded_items_do_not_shift_the_boundary_of_cached_functions() {
    const DEPENDENCY: &str = r#"#if[profile=release]
fn unused %fn void i32 \void: unavailable
pub fn saved %fn void i32 \void: 7
"#;
    // 編集位置の宣言も対象外にすると、有効な関数列の末尾に記録境界が来る。
    for (entry, tail, checked) in [
        ("saved", "", 1),
        ("main", "fn main %fn void i32 \\void: saved\n", 3),
    ] {
        let mut cache = session();
        for n in [3, 4] {
            let source = alloc::format!(
                "#entry {entry}\n#target core\n#no_prelude\n#import \"./lib\" as *\n\
                 #if[profile=release]\nfn inactive %fn void i32 \\void: {n}\n{tail}"
            );
            let cached = check(&mut cache, &source, DEPENDENCY).unwrap();
            let fresh = check(&mut session(), &source, DEPENDENCY).unwrap();
            assert_eq!(cached.wasm, fresh.wasm);
        }
        let stats = cache.body_prefix_stats();
        assert_eq!((stats.stores, stats.hits, stats.reused_functions), (1, 1, 1));
        assert_eq!(stats.checked_functions, checked);
    }
}

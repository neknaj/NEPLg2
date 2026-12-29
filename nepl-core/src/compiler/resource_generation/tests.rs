use super::*;
use crate::compiler::{
    compile_module_in_session, BuildProfile, CompilationArtifact, CompilationArtifactOptions,
    CompileOptions, PublicInterfaceArtifactInputs, ResourceSummaryProofArtifactCacheOptions, SessionCaches,
};
use crate::effects::RawMemoryOp;
use crate::source_map::{SourceCapabilitySpan, SourceCapabilityUseSite};
use crate::span::Span;

mod body_replay;

const MAIN: &str = "#entry main\n#target core\n#no_prelude\nfn main %fn void i32 \\void: 7\n";

fn session() -> ResourceSummaryValueCache {
    let mut cache = ResourceSummaryValueCache::new();
    cache.disable_stable_entry_collection();
    cache
}

fn sources(text: &str, dep: &str) -> SourceMap {
    let mut map = SourceMap::new();
    let file = map.add("/main.nepl", String::from(text));
    map.add("/lib.nepl", String::from(dep));
    map.record_import(file, "./lib", String::from("/lib.nepl"));
    map
}

fn compile(
    cache: &mut ResourceSummaryValueCache,
    sources: &SourceMap,
    options: CompileOptions,
    dependency: Option<u64>,
    proof: Option<&[u8]>,
) -> Result<CompilationArtifact, CoreError> {
    let id = FileId(0);
    let lex = crate::lexer::lex(id, sources.get(id).unwrap());
    let module = crate::parser::parse_tokens(id, lex).module.unwrap();
    compile_ast(cache, sources, module, options, dependency, proof)
}

fn compile_ast(
    cache: &mut ResourceSummaryValueCache,
    sources: &SourceMap,
    module: crate::ast::Module,
    options: CompileOptions,
    dependency: Option<u64>,
    proof: Option<&[u8]>,
) -> Result<CompilationArtifact, CoreError> {
    compile_module_in_session(
        module,
        Some(sources),
        options,
        CompilationArtifactOptions::default(),
        PublicInterfaceArtifactInputs::new(dependency, None, &[]),
        ResourceSummaryProofArtifactCacheOptions {
            stdlib_content_hash: Some(17),
            preseed_artifact_bytes: proof,
            ..ResourceSummaryProofArtifactCacheOptions::none()
        },
        SessionCaches { resources: Some(cache), ..SessionCaches::default() },
    )
}

fn run(cache: &mut ResourceSummaryValueCache, sources: &SourceMap) -> CompilationArtifact {
    compile(cache, sources, CompileOptions::default(), Some(5), None).unwrap()
}

fn with_dependency(source: &str, dependency: &str) -> crate::ast::Module {
    let parse = |id, source: &str| {
        crate::parser::parse_tokens(id, crate::lexer::lex(id, source)).module.unwrap()
    };
    let mut module = parse(FileId(0), source);
    let mut items = parse(FileId(1), dependency).root.items;
    items.append(&mut module.root.items);
    module.root.items = items;
    module
}

#[test]
fn edits_recheck_the_root_and_keep_only_successful_dependency_bodies() {
    const LIB: &str = "fn hidden %fn void str \\void: \"A\"\n";
    let check = |cache: &mut ResourceSummaryValueCache, root: &str, dep: &str| {
        compile_ast(
            cache, &sources(root, dep), with_dependency(root, dep),
            CompileOptions::default(), Some(5), None,
        )
    };
    let mut cache = session();
    let original = MAIN.replace(": 7", ": 12345");
    let first = check(&mut cache, &original, LIB).unwrap();
    let cold = cache.body_prefix_stats();
    assert_eq!((cold.stores, cold.hits, cold.checked_functions), (1, 0, 2));
    assert_eq!(cold.retained_functions, 1);
    let edit = original.replace("12345", "12346");
    let second = check(&mut cache, &edit, LIB).unwrap();
    let fresh = check(&mut session(), &edit, LIB).unwrap();
    assert_ne!(first.wasm, second.wasm);
    assert_eq!(second.wasm, fresh.wasm);
    assert_eq!(second.wat_comments, fresh.wat_comments);
    let edited = cache.body_prefix_stats();
    assert_eq!((edited.hits, edited.reused_functions, edited.checked_functions), (1, 1, 3));
    // Resource IR の失効後も、同じ編集区間の依存関数を再利用できる。
    check(&mut cache, &original, LIB).unwrap();
    assert_eq!(cache.body_prefix_stats().hits, 2);
    let invalid = original.replace("12345", "false");
    let CoreError::Diagnostics(actual) = check(&mut cache, &invalid, LIB).unwrap_err() else {
        panic!("expected a type error in the new body");
    };
    let CoreError::Diagnostics(expected) = check(&mut session(), &invalid, LIB).unwrap_err() else {
        panic!("expected a type error in a fresh session");
    };
    assert_eq!(actual, expected);
    let failed = cache.body_prefix_stats();
    assert_eq!((failed.hits, failed.retained_functions), (2, 0));
    check(&mut cache, &original, LIB).unwrap();
    let changed = LIB.replace('A', "B");
    check(&mut cache, &original, &changed).unwrap();
    assert_eq!(cache.body_prefix_stats().stores, 3);
    check(&mut cache, &alloc::format!("// offset\n{original}"), &changed).unwrap();
    assert_eq!(cache.body_prefix_stats().stores, 4);
    let shorter = alloc::format!("// offset\n{MAIN}");
    let next = check(&mut cache, &shorter, &changed).unwrap();
    assert_eq!(next.wasm, check(&mut session(), &shorter, &changed).unwrap().wasm);
    assert_eq!(cache.body_prefix_stats().hits, 3);
    let trailing_comment = alloc::format!("{shorter}// comment\n");
    check(&mut cache, &trailing_comment, &changed).unwrap();
    assert_eq!(cache.body_prefix_stats().stores, 5);
    cache.clear();
    assert_eq!(cache.body_prefix_stats(), BodyPrefixStats::default());
}

#[test]
fn replay_preserves_typed_hir_type_numbers_and_dependency_warnings() {
    use crate::compiler::{compile_module_with_typed_hir_and_options, TypedHirCompileOptions};
    use crate::diagnostic::Severity;

    const LIB: &str =
        "fn outer %fn void i32 \\void: 0\nfn warned %fn i32 i32 \\outer: outer\n";
    let inspect = |cache: &mut ResourceSummaryValueCache, source: &str, dependency: &str| {
        let mut typed = None;
        let (diagnostics, output) = compile_module_with_typed_hir_and_options(
            &with_dependency(source, dependency),
            &sources(source, dependency),
            TypedHirCompileOptions {
                dependency_public_surface_hash: Some(5),
                stdlib_content_hash: Some(17),
                resource_summary_value_cache: Some(cache),
                ..Default::default()
            },
            |module, types| typed = Some((alloc::format!("{module:?}"), types.clone())),
        ).unwrap();
        (typed.unwrap(), diagnostics, output.wasm)
    };
    let mut cache = session();
    let (_, warnings, _) = inspect(&mut cache, MAIN, LIB);
    assert!(warnings.iter().any(|d| {
        d.severity == Severity::Warning && d.primary.span.file_id == FileId(1)
    }));
    let edited = MAIN.replace(": 7", ": 8");
    let ((hir, types), diagnostics, wasm) = inspect(&mut cache, &edited, LIB);
    let ((reference, reference_types), expected, bytes) = inspect(&mut session(), &edited, LIB);
    assert_eq!(cache.body_prefix_stats().hits, 1);
    assert_eq!(diagnostics, warnings);
    assert_eq!(diagnostics, expected);
    assert_eq!(hir, reference);
    assert!(types.same_codegen_types(&reference_types));
    assert_eq!(wasm, bytes);
    let fixed = LIB.replace("\\outer: outer", "\\other: other");
    let ((hir, types), diagnostics, wasm) = inspect(&mut cache, &edited, &fixed);
    let ((reference, reference_types), expected, bytes) = inspect(&mut session(), &edited, &fixed);
    assert_eq!(cache.body_prefix_stats().hits, 1);
    assert!(diagnostics.iter().all(|d| d.primary.span.file_id != FileId(1)));
    assert_eq!(diagnostics, expected);
    assert_eq!(hir, reference);
    assert!(types.same_codegen_types(&reference_types));
    assert_eq!(wasm, bytes);
}

#[test]
fn body_replay_requires_the_same_mode_dependencies_and_permissions_without_external_proof() {
    const LIB: &str = "fn hidden %fn void i32 \\void: 1\n";
    let map = sources(MAIN, LIB);
    let mut cache = session();
    let check = |cache: &mut ResourceSummaryValueCache, map: &SourceMap, mode, proof: Option<&[u8]>| {
        let options = CompileOptions { test_mode: mode, ..Default::default() };
        compile_ast(cache, map, with_dependency(MAIN, LIB), options, Some(5), proof).unwrap()
    };
    check(&mut cache, &map, false, None);
    check(&mut cache, &map, true, None);
    assert_eq!(cache.body_prefix_stats().stores, 2);
    let mut changed = sources(MAIN, LIB);
    changed.record_import(FileId(0), "./lib", String::from("/other.nepl"));
    check(&mut cache, &changed, true, None);
    assert_eq!(cache.body_prefix_stats().stores, 3);
    check(&mut cache, &changed, true, Some(b"broken"));
    assert_eq!(cache.body_prefix_stats().retained_functions, 0);
    check(&mut cache, &map, false, None);
    let mut privileged = sources(MAIN, LIB);
    let mut caps = SourceCapabilities::none();
    caps.insert_use_site(SourceCapabilityUseSite::RawMemoryOperationBoundary {
        operation: RawMemoryOp::Load,
        span: SourceCapabilitySpan::from_span(Span::new(FileId(0), 0, 1)),
    });
    privileged.set_capabilities(FileId(0), caps);
    check(&mut cache, &privileged, false, None);
    assert_eq!(cache.body_prefix_stats().retained_functions, 0);
    assert_eq!(cache.body_prefix_stats().hits, 0);
}

#[test]
fn unchanged_source_map_and_hashes_do_not_hide_an_invalid_dependency_body() {
    const VALID: &str = "fn unused %fn void i32 \\void: 12345\n";
    const INVALID: &str = "fn unused %fn void i32 \\void: false\n";
    let map = sources(MAIN, VALID);
    // 依存先の関数を先に配置する。Rust の呼び出し側は AST と SourceMap を別々に指定できる。
    let check = |cache: &mut ResourceSummaryValueCache, dependency: &str| {
        compile_ast(cache, &map, with_dependency(MAIN, dependency), CompileOptions::default(), Some(5), None)
    };
    let mut cache = session();
    let first = check(&mut cache, VALID).unwrap();
    assert_eq!(cache.body_prefix_stats().stores, 1);
    let CoreError::Diagnostics(expected) = check(&mut session(), INVALID).unwrap_err() else {
        panic!("expected a type error in the unused function");
    };
    assert!(expected.iter().any(|d| d.primary.span.file_id == FileId(1)));
    let CoreError::Diagnostics(actual) = check(&mut cache, INVALID).unwrap_err() else {
        panic!("expected a type error in the unused function");
    };
    assert_eq!(actual, expected);
    assert!(cache.generation.current.is_none());
    assert_eq!(check(&mut cache, VALID).unwrap().wasm, first.wasm);
}

#[test]
fn reuse_only_the_last_complete_generation_and_reset_on_clear() {
    let first = sources(MAIN, "a");
    let second = sources(&MAIN.replace(": 7", ": 8"), "a");
    let mut cache = session();
    let expected = run(&mut cache, &first);
    let plan = cache.generation.current.as_ref().unwrap().gates.drops.clone();
    assert_eq!(run(&mut cache, &first).wasm, expected.wasm);
    assert_eq!(cache.generation.current.as_ref().unwrap().gates.drops, plan);
    assert_eq!(run(&mut cache, &second).wasm, run(&mut session(), &second).wasm);
    assert_eq!(run(&mut cache, &first).wasm, expected.wasm);
    let stats = cache.resource_generation_stats();
    assert_eq!((stats.cold, stats.hits, stats.misses), (1, 1, 2));
    assert_eq!((stats.stores, stats.checks), (3, 3));
    cache.clear();
    assert_eq!(cache.resource_generation_stats(), ResourceGenerationStats::default());
    assert!(cache.generation.current.is_none());
    run(&mut cache, &first);
    assert_eq!(cache.resource_generation_stats().cold, 1);
}

#[test]
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "none")))]
fn generation_replay_skips_dependency_inventory_and_an_edit_rebuilds_it_once() {
    use crate::resource::ResourceCheckInputs;

    let first = sources(MAIN, "a");
    let edited = sources(&MAIN.replace(": 7", ": 8"), "a");
    let mut cache = session();
    let count = ResourceCheckInputs::dependency_inventory_builds;
    let before = count();
    let original = run(&mut cache, &first);
    assert_eq!(count() - before, 1);
    assert_eq!(run(&mut cache, &first).wasm, original.wasm);
    assert_eq!(cache.resource_generation_stats().hits, 1);
    assert_eq!(count() - before, 1);
    let current = run(&mut cache, &edited);
    assert_eq!(cache.resource_generation_stats().misses, 1);
    assert_eq!(count() - before, 2);
    assert_eq!(current.wasm, run(&mut session(), &edited).wasm);
}

#[test]
fn changes_to_literal_values_that_leave_the_entire_instruction_stream_unchanged() {
    let body = "#entry main\n#target core\n#no_prelude\nfn take %fn f32 i32 \\_: 9\nfn main %fn void i32 \\void: take 1.25\n";
    let first = sources(body, "");
    let second = sources(&body.replace("1.25", "3.75"), "");
    let mut cache = session();
    run(&mut cache, &first);
    assert_eq!(run(&mut cache, &second).wasm, run(&mut session(), &second).wasm);
    assert_eq!(cache.resource_generation_stats().hits, 1);
    assert_eq!(cache.resource_generation_stats().checks, 1);
}

#[cfg(all(not(target_os = "none"), target_has_atomic = "ptr"))]
#[test]
fn entry_edits_prove_the_same_dependencies_for_both_checks() {
    const LIB: &str = "fn hidden %fn void i32 \\void: 7\n";
    // 依存先の本体を再利用できる編集範囲は入口ファイルの先頭の関数である。
    let body = "#entry main\n#target core\n#no_prelude\nfn main %fn void i32 \\void: take 1.25\nfn take %fn f32 i32 \\_: 9\n";
    let edited = body.replace("1.25", "3.75");
    let check = |cache: &mut ResourceSummaryValueCache, map: &SourceMap| {
        let module = with_dependency(map.get(FileId(0)).unwrap(), map.get(FileId(1)).unwrap());
        compile_ast(cache, map, module, CompileOptions::default(), Some(5), None).unwrap()
    };
    let mut cache = session();
    let mut map = sources(body, LIB);
    map.begin_entry_edits(FileId(0));
    let original = check(&mut cache, &map);
    assert!(map.replace_unprivileged_source(FileId(0), &edited));
    let current = check(&mut cache, &map);
    assert_ne!(original.wasm, current.wasm);
    let fresh = check(&mut session(), &sources(&edited, LIB));
    assert_eq!(current.wasm, fresh.wasm);
    assert_eq!(cache.body_prefix_stats().hits, 1);
    let stats = cache.resource_generation_stats();
    assert_eq!(stats.hits, 1);
    assert_eq!((stats.dependency_snapshot_hits, stats.file_comparisons), (2, 0));

    // 別に読み込んだ同じ内容なら、最初の検査で 2 ファイルを照合して識別子を引き継ぐ。
    let mut other = sources(&edited, LIB);
    other.begin_entry_edits(FileId(0));
    assert_eq!(check(&mut cache, &other).wasm, current.wasm);
    let stats = cache.resource_generation_stats();
    assert_eq!(stats.hits, 2);
    assert_eq!((stats.dependency_snapshot_hits, stats.file_comparisons), (3, 2));
    assert!(other.replace_unprivileged_source(FileId(0), body));
    assert_eq!(check(&mut cache, &other).wasm, original.wasm);
    let stats = cache.resource_generation_stats();
    assert_eq!(stats.hits, 3);
    assert_eq!((stats.dependency_snapshot_hits, stats.file_comparisons), (5, 2));

    // 本文、ファイルの並びと権限が同一でも、入口の import の解決先は独立に照合する。
    other.record_import(FileId(0), "./lib", String::from("/elsewhere.nepl"));
    other.begin_entry_edits(FileId(0));
    assert_eq!(check(&mut cache, &other).wasm, check(&mut session(), &other).wasm);
    let stats = cache.resource_generation_stats();
    assert_eq!((stats.hits, stats.misses), (3, 1));
    assert_eq!(stats.dependency_snapshot_hits, 5);
    assert!(stats.file_comparisons > 2);
}

#[cfg(all(not(target_os = "none"), target_has_atomic = "ptr"))]
#[test]
fn changes_outside_the_entry_body_require_a_new_dependency_check() {
    let mut map = sources(MAIN, "a");
    map.begin_entry_edits(FileId(0));
    assert!(map.edit_dependencies(FileId(1)).is_none());
    let mut cache = session();
    run(&mut cache, &map);
    let generation = cache.generation.current.as_mut().unwrap();
    let mut stats = ResourceGenerationStats::default();

    let mut redirected = map.clone();
    redirected.record_import(FileId(0), "./lib", String::from("/elsewhere.nepl"));
    assert!(!generation.same_files(&redirected, &mut stats));
    let mut extended = map.clone();
    extended.add("/other.nepl", String::from("a"));
    assert!(!generation.same_files(&extended, &mut stats));
    let mut caps = SourceCapabilities::none();
    caps.insert_use_site(SourceCapabilityUseSite::RawMemoryOperationBoundary {
        operation: RawMemoryOp::Load,
        span: SourceCapabilitySpan::from_span(Span::new(FileId(0), 0, 1)),
    });
    let mut privileged = map.clone();
    privileged.set_capabilities(FileId(0), caps);
    assert!(!generation.same_files(&privileged, &mut stats));
    privileged.begin_entry_edits(FileId(0));
    assert!(privileged.edit_dependencies(FileId(0)).is_none());
    assert!(!privileged.replace_unprivileged_source(FileId(0), MAIN));

    // 複製側の更新は元の表を失効させない。元の表でも依存先を変更した時点で失効する。
    assert_eq!(stats.dependency_snapshot_hits, 0);
    assert!(generation.same_files(&map, &mut stats));
    assert!(map.replace_unprivileged_source(FileId(1), "b"));
    assert!(!generation.same_files(&map, &mut stats));
    assert_eq!(stats.dependency_snapshot_hits, 1);
}

#[test]
fn compare_dependencies_import_edges_types_spans_and_configuration_beyond_hashes() {
    let first = sources(MAIN, "a");
    let mut cache = session();
    run(&mut cache, &first);
    let cached = cache.generation.current.as_mut().unwrap();
    cached.types.register_drop_impl_target(cached.types.i32());
    run(&mut cache, &first);
    assert_eq!(cache.resource_generation_stats().misses, 1);
    let mut changed = sources(MAIN, "b");
    run(&mut cache, &changed);
    assert_eq!(cache.resource_generation_stats().misses, 2);
    changed.record_import(FileId(0), "./lib", String::from("/other.nepl"));
    run(&mut cache, &changed);
    assert_eq!(cache.resource_generation_stats().misses, 3);
    let mut moved = sources(&MAIN.replace("fn main", "// offset\nfn main"), "b");
    moved.record_import(FileId(0), "./lib", String::from("/other.nepl"));
    run(&mut cache, &moved);
    assert_eq!(cache.resource_generation_stats().misses, 4);
    let mut options = CompileOptions { profile: Some(BuildProfile::Release), ..CompileOptions::default() };
    compile(&mut cache, &moved, options, Some(5), None).unwrap();
    options.test_mode = true;
    compile(&mut cache, &moved, options, Some(5), None).unwrap();
    compile(&mut cache, &moved, options, Some(6), None).unwrap();
    assert_eq!(cache.resource_generation_stats().misses, 7);
    assert_eq!(cache.resource_generation_stats().hits, 0);
}

#[test]
fn repeat_effect_gate_and_invalidate_when_source_permissions_change() {
    let mut map = sources(MAIN, "a");
    let mut cache = session();
    run(&mut cache, &map);
    let span = Span::new(FileId(0), 0, 1);
    let mut capabilities = SourceCapabilities::none();
    capabilities.insert_use_site(SourceCapabilityUseSite::RawMemoryOperationBoundary {
        operation: RawMemoryOp::Load,
        span: SourceCapabilitySpan::from_span(span),
    });
    map.set_capabilities(FileId(0), capabilities);
    run(&mut cache, &map);
    assert_eq!(cache.resource_generation_stats().misses, 1);
    // 許可判定を再実行する経路を、同じ位置に異なる操作の診断を与えて検証する。
    let raw = |operation| ResourceEffectBoundaryDiagnostic::RawMemoryOutsideBoundary {
        function: String::from("main"), operation, span,
    };
    cache.generation.current.as_mut().unwrap().gates.effects.push(raw(RawMemoryOp::Load));
    run(&mut cache, &map);
    assert_eq!(cache.resource_generation_stats().hits, 1);
    cache.generation.current.as_mut().unwrap().gates.effects.push(raw(RawMemoryOp::Store));
    let error = compile(&mut cache, &map, CompileOptions::default(), Some(5), None).unwrap_err();
    let CoreError::Diagnostics(diagnostics) = error else { panic!("expected an effect diagnostic") };
    assert!(diagnostics.contains(&super::super::resource_effect_boundary_diagnostic_to_error(
        &raw(RawMemoryOp::Store),
    )));
    assert!(cache.generation.current.is_none());
    assert_eq!(cache.resource_generation_stats().failures, 1);
    run(&mut cache, &map);
    map.set_capabilities(FileId(0), SourceCapabilities::none());
    run(&mut cache, &map);
    assert_eq!(cache.resource_generation_stats().misses, 2);
}

#[test]
fn reject_incomplete_generations_and_keep_explicit_proof_loading_separate() {
    let map = sources(MAIN, "a");
    let mut cache = session();
    let expected = run(&mut cache, &map);
    let from_bytes = compile(&mut cache, &map, CompileOptions::default(), Some(5), Some(b"bad")).unwrap();
    assert_eq!(from_bytes.wasm, expected.wasm);
    assert!(from_bytes.resource_summary_proof_preseed_report.unwrap().codec_error.is_some());
    assert!(cache.generation.current.is_none());
    compile(&mut cache, &map, CompileOptions::default(), None, None).unwrap();
    assert_eq!(cache.resource_generation_stats().bypasses, 2);
    run(&mut cache, &map);
    let invalid = sources(&MAIN.replace(": 7", ": true"), "a");
    assert!(compile(&mut cache, &invalid, CompileOptions::default(), Some(5), None).is_err());
    assert!(cache.generation.current.is_none());
    run(&mut cache, &map);
    // 破棄挿入や出力検証が失敗すれば、静的検査を通過した結果も公開しない。
    let result: Result<(), CoreError> = in_session(Some(&mut cache), |cache| {
        cache.unwrap().generation.phase = Phase::Checked;
        Err(CoreError::internal("emission failed"))
    });
    assert!(result.is_err());
    assert!(cache.generation.current.is_none());
    assert_eq!(cache.resource_generation_stats().failures, 2);
    let mut persistent = ResourceSummaryValueCache::new();
    run(&mut persistent, &map);
    run(&mut persistent, &map);
    assert_eq!(persistent.resource_generation_stats(), ResourceGenerationStats::default());
}

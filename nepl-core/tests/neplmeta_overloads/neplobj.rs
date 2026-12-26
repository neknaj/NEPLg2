//! 公開宣言から復元した呼び出しをコード断片と結合し、通常コンパイルと実行結果を比較する。

use super::*;
use nepl_core::artifact::{
    NeplObjDirectCallFragmentArtifact as Fragment,
    NeplObjDirectCallFragmentExportRequest as Request,
    NeplObjDirectCallFragmentLookupProbe as Probe, NeplObjDirectCallFragmentStore as Store,
    NeplObjDirectCallKey,
};
use nepl_core::compiler::compile_module_with_source_map_artifact_options_public_interface_artifacts_resource_summary_value_cache_and_neplproof as compile;
use nepl_core::diagnostic_codes::{BackendDiagnosticCode, DiagnosticCode};
use nepl_core::{
    CompilationArtifact, CoreError, PublicInterfaceArtifactInputs,
    ResourceSummaryProofArtifactCacheOptions,
};

fn source(arg: &str) -> String {
    format!("#entry main\n#no_prelude\n#import \"dep\" as *\nfn main %fn void i32 \\void:\n    pick {arg}\n")
}

fn restored(main: &str, dep: &str, count: usize) -> LoadResult {
    let mut session = Session::new();
    let source = session.load(main, dep, Lookup::Missing);
    session.save(dep, &source.nepl_meta_edge_probes[0]);
    session.load(main, dep, Lookup::Restored(count))
}

fn requests(loaded: &LoadResult) -> Vec<Request> {
    let probe = &loaded.nepl_meta_edge_probes[0];
    loaded.materialized_public_surfaces[0]
        .table
        .entries
        .iter()
        .filter_map(|entry| {
            let PublicSurfaceShape::Callable(callable) = &entry.surface else {
                return None;
            };
            Some(Request {
                link_symbol: callable.link_symbol.clone().unwrap(),
                target_source_key_hash: probe.target_source_key_hash,
                dependency_public_surface_hash: probe.dependency_public_surface_hash,
                source_capability_policy_hash: probe
                    .target_source_capability_policy_set_hash
                    .unwrap(),
            })
        })
        .collect()
}

fn lookup(store: &mut Store, loaded: &LoadResult) -> Vec<Fragment> {
    let probe = &loaded.nepl_meta_edge_probes[0];
    store.matching_direct_call_fragments_for_probes(
        TARGET,
        PROFILE,
        None,
        &[Probe {
            module_path: &probe.target_module_path,
            target_source_key_hash: probe.target_source_key_hash,
            source_capability_policy_hash: probe.target_source_capability_policy_set_hash,
            dependency_public_surface_hash: probe.dependency_public_surface_hash,
            surface: &loaded.materialized_public_surfaces[0].table,
        }],
    )
}

fn emit(
    loaded: &LoadResult,
    target: CompileTarget,
    fragments: &[Fragment],
    requests: &[Request],
) -> Result<CompilationArtifact, CoreError> {
    compile(
        loaded.module.clone(),
        Some(&loaded.source_map),
        CompileOptions {
            target: Some(target),
            profile: Some(PROFILE),
            verbose: false,
            test_mode: false,
        },
        Default::default(),
        PublicInterfaceArtifactInputs::with_neplobj_direct_call_fragments_and_export_requests(
            None,
            loaded.module_surface.as_ref(),
            &loaded.materialized_public_surfaces,
            fragments,
            requests,
        ),
        None,
        ResourceSummaryProofArtifactCacheOptions::none(),
    )
}

fn execute(compiled: &CompilationArtifact) -> i32 {
    let engine = wasmi::Engine::default();
    let module = wasmi::Module::new(&engine, &compiled.wasm[..]).unwrap();
    let mut store = wasmi::Store::new(&engine, ());
    let instance = wasmi::Linker::new(&engine)
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    instance
        .get_typed_func::<(), i32>(&store, "main")
        .unwrap()
        .call(&mut store, ())
        .unwrap()
}

#[test]
fn overloads_with_the_same_wasm_abi_keep_separate_bodies() {
    let dep = r#"#no_prelude
pub fn pick %fn i32 i32 \x: 17
pub fn pick %fn bool i32 \x: 42
"#;
    let mut store = Store::new();
    for (arg, value) in [("1", 17), ("true", 42)] {
        let main = source(arg);
        let loaded = restored(&main, dep, 2);
        if arg == "true" {
            let stale = lookup(&mut store, &loaded);
            assert_eq!(stale.len(), 1);
            requires_source(emit(&loaded, TARGET, &stale, &[]));
        }
        let cold = emit(&uncached(&main, dep), TARGET, &[], &requests(&loaded)).unwrap();
        assert_eq!(execute(&cold), value);
        assert_eq!(cold.neplobj_direct_call_fragments.len(), 1);
        store
            .store(cold.neplobj_direct_call_fragments[0].clone())
            .unwrap();
    }
    assert_eq!(store.len(), 2);
    for (arg, value) in [("true", 42), ("1", 17)] {
        let loaded = restored(&source(arg), dep, 2);
        let fragments = lookup(&mut store, &loaded);
        assert_eq!(fragments.len(), 2);
        assert_eq!(
            execute(&emit(&loaded, TARGET, &fragments, &[]).unwrap()),
            value
        );
    }
    let both = source("true").replace("pick true", "let first pick 1;\n    pick true");
    let loaded = restored(&both, dep, 2);
    let cold = emit(&uncached(&both, dep), TARGET, &[], &requests(&loaded)).unwrap();
    assert_eq!(cold.neplobj_direct_call_fragments.len(), 2);
    assert_eq!(execute(&cold), 42);
    let cached = emit(&loaded, TARGET, &lookup(&mut store, &loaded), &[]).unwrap();
    assert_eq!(execute(&cached), 42);
}

#[test]
fn relocated_calls_do_not_reuse_a_previous_source_revision() {
    let dep = r#"#no_prelude
pub fn answer %fn i32 i32 \x: 17
pub fn pick %fn i32 i32 \x: answer x
"#;
    let main = source("1");
    let mut store = Store::new();
    let first = restored(&main, dep, 1);
    let cold = emit(&uncached(&main, dep), TARGET, &[], &requests(&first)).unwrap();
    assert_eq!(execute(&cold), 17);
    assert_eq!(cold.neplobj_direct_call_fragments.len(), 2);
    for fragment in cold.neplobj_direct_call_fragments {
        store.store(fragment).unwrap();
    }
    let changed = dep.replace("17", "42");
    let second = restored(&main, &changed, 1);
    assert!(lookup(&mut store, &second).is_empty());
    let updated = emit(&uncached(&main, &changed), TARGET, &[], &requests(&second)).unwrap();
    assert_eq!(execute(&updated), 42);
    let mut fragments = updated.neplobj_direct_call_fragments;
    assert_eq!(fragments.len(), 2);
    let index = fragments
        .iter()
        .position(|f| f.key().link_symbol.name == "pick")
        .unwrap();
    store.store(fragments.remove(index)).unwrap();
    let partial = lookup(&mut store, &second);
    assert!(partial.is_empty());
    requires_source(emit(&second, TARGET, &partial, &[]));
    store.store(fragments.pop().unwrap()).unwrap();
    let matching = lookup(&mut store, &second);
    assert_eq!(matching.len(), 2);
    assert_eq!(execute(&emit(&second, TARGET, &matching, &[]).unwrap()), 42);
}

#[test]
fn generic_instances_are_not_recorded_as_calls_without_type_arguments() {
    let dep = "#no_prelude\npub fn pick <.T> %fn .T i32 \\x: 19\n";
    for arg in ["1", "true"] {
        let main = source(arg);
        let loaded = restored(&main, dep, 1);
        let cold = emit(&uncached(&main, dep), TARGET, &[], &requests(&loaded)).unwrap();
        assert_eq!(execute(&cold), 19);
        assert!(cold.neplobj_direct_call_fragments.is_empty(), "{arg}");
    }
}

fn requires_source(result: Result<CompilationArtifact, CoreError>) {
    let Err(CoreError::Diagnostics(errors)) = result else {
        panic!("expected the compiler to require a source body")
    };
    assert!(
        errors.iter().any(|error| error.code
            == DiagnosticCode::Backend(BackendDiagnosticCode::MaterializedFunctionBodyMissing,)),
        "{errors:?}"
    );
}

#[test]
fn generic_and_concrete_declarations_can_share_the_same_instantiated_type() {
    let dep = r#"#no_prelude
pub fn pick %fn i32 i32 \x: 17
pub fn pick <.T> %fn .T i32 \x: 19
"#;
    let main = source("1");
    let concrete = restored(&main, dep, 2);
    let original = emit(&uncached(&main, dep), TARGET, &[], &requests(&concrete)).unwrap();
    assert_eq!(execute(&original), 17);
    assert_eq!(original.neplobj_direct_call_fragments.len(), 1);
    let mut store = Store::new();
    store
        .store(original.neplobj_direct_call_fragments[0].clone())
        .unwrap();
    let compiled = emit(&concrete, TARGET, &lookup(&mut store, &concrete), &[]).unwrap();
    assert_eq!(execute(&compiled), 17);

    let explicit = main.replace("pick 1", "pick<i32> 1");
    let generic = restored(&explicit, dep, 2);
    let cached = lookup(&mut store, &generic);
    assert_eq!(cached.len(), 1);
    requires_source(emit(&generic, TARGET, &cached, &[]));
    let generated = emit(&uncached(&explicit, dep), TARGET, &[], &requests(&generic)).unwrap();
    assert_eq!(execute(&generated), 19);
    assert!(generated.neplobj_direct_call_fragments.is_empty());
}

#[test]
fn hir_export_rejects_a_specialization_matching_another_declaration() {
    let dep = r#"#no_prelude
pub fn pick %fn i32 i32 \x: 17
pub fn pick <.T> %fn .T i32 \x: 19
"#;
    for (call, expected) in [("pick 1", 1), ("pick<i32> 1", 0)] {
        let main = source("1").replace("pick 1", call);
        let declared = restored(&main, dep, 2);
        let loaded = uncached(&main, dep);
        let mut checked = typecheck_with_materialized_public_surfaces(
            &loaded.module,
            TARGET,
            PROFILE,
            Some(&loaded.source_map),
            &[],
        );
        let mono =
            nepl_core::monomorphize::monomorphize(&mut checked.types, checked.module.unwrap());
        let fragments = nepl_core::codegen_wasm::export_neplobj_direct_call_fragments_for_wasm(
            &checked.types,
            &mono.module,
            &loaded.source_map,
            TARGET,
            PROFILE,
            None,
            &requests(&declared),
        );
        assert_eq!(fragments.len(), expected, "{call}");
    }
}

#[test]
fn incompatible_fragments_require_the_source_body() {
    use nepl_core::codegen_wasm::{
        generate_wasm_with_neplobj_direct_call_fragments as assemble,
        plan_neplobj_direct_call_fragments_for_wasm as plan,
    };

    let dep = "#no_prelude\npub fn pick %fn i32 i32 \\x: 17\n";
    let main = source("1");
    let loaded = restored(&main, dep, 1);
    let cold = uncached(&main, dep);
    let requests = requests(&loaded);
    let original = emit(&cold, TARGET, &[], &requests).unwrap();
    let fragment = &original.neplobj_direct_call_fragments[0];
    let wasi = emit(&cold, CompileTarget::Wasi, &[], &requests).unwrap();
    let checked = typecheck_with_materialized_public_surfaces(
        &loaded.module,
        TARGET,
        PROFILE,
        Some(&loaded.source_map),
        &loaded.materialized_public_surfaces,
    );
    let hir = checked.module.unwrap();
    let valid = std::slice::from_ref(fragment);
    assert!(plan(&checked.types, &hir, valid).is_ok());
    assert!(assemble(&checked.types, &hir, valid).is_ok());
    let mut feature = fragment.key().clone();
    feature.backend_feature_set_hash ^= 1;
    let key = fragment.key();
    let variant = |profile, stdlib, generic| {
        Fragment::new(
            NeplObjDirectCallKey::new(
                TARGET,
                profile,
                stdlib,
                key.link_symbol.clone(),
                key.target_source_key_hash,
                key.selected_callable_body_hash,
                generic,
                key.dependency_public_surface_hash,
                key.source_capability_policy_hash,
            ),
            fragment.backend().clone(),
        )
    };
    for (kind, incompatible) in [
        ("target", wasi.neplobj_direct_call_fragments[0].clone()),
        (
            "features",
            Fragment::new(feature, fragment.backend().clone()),
        ),
        (
            "generic",
            variant(PROFILE, None, key.generic_instantiation_hash ^ 1),
        ),
        (
            "profile",
            variant(BuildProfile::Release, None, key.generic_instantiation_hash),
        ),
        (
            "stdlib",
            variant(PROFILE, Some(7), key.generic_instantiation_hash),
        ),
    ] {
        let mut store = Store::new();
        store.store(incompatible.clone()).unwrap();
        assert!(lookup(&mut store, &loaded).is_empty(), "{kind}");
        let request = &requests[0];
        assert!(
            !store.may_have_fragment_for_probe_context(
                TARGET,
                PROFILE,
                None,
                request.target_source_key_hash,
                Some(request.source_capability_policy_hash),
                request.dependency_public_surface_hash,
            ),
            "{kind}"
        );
        let fragments = std::slice::from_ref(&incompatible);
        if matches!(kind, "target" | "features" | "generic") {
            assert!(plan(&checked.types, &hir, fragments).is_err(), "{kind}");
            assert!(assemble(&checked.types, &hir, fragments).is_err(), "{kind}");
        }
        requires_source(emit(&loaded, TARGET, fragments, &[]));
        let regenerated = emit(&cold, TARGET, &[], &requests).unwrap();
        assert_eq!(execute(&regenerated), 17);
        assert_eq!(regenerated.wasm, original.wasm);
    }
}

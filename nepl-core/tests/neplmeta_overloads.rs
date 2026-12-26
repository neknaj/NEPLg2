//! 依存モジュールの公開宣言を保存し、別の型検査環境で復元した候補を照合する。

use nepl_core::artifact::{
    nepl_meta_artifact_pre_typecheck_envelope_for_module_surface_with_source_identity,
    NeplMetaArtifactCompatibilityReject, NeplMetaArtifactStore, NeplMetaArtifactStoreReject,
};
use nepl_core::compiler::compile_nepl_meta_artifact_with_source_identity;
use nepl_core::diagnostic::Severity;
use nepl_core::hir::{FuncRef, HirBody, HirExprKind};
use nepl_core::loader::{
    LoadResult, Loader, LoaderSessionCache, NeplMetaDependencyEdgePreTypecheckProbe,
};
use nepl_core::typecheck::{
    materialized_callable_symbol_for_link_symbol, typecheck_with_materialized_public_surfaces,
    PublicSurfaceShape, PublicTypeTerm,
};
use nepl_core::{BuildProfile, CompileOptions, CompileTarget};
use std::path::PathBuf;

#[path = "neplmeta_overloads/neplobj.rs"]
mod neplobj;

const ROOT: &str = "/neplmeta-test/stdlib";
const ENTRY: &str = "/neplmeta-test/main.nepl";
const TARGET: CompileTarget = CompileTarget::Wasm;
const PROFILE: BuildProfile = BuildProfile::Debug;

struct Session {
    cache: LoaderSessionCache,
    store: NeplMetaArtifactStore,
}

#[derive(Debug, PartialEq)]
enum Lookup {
    Missing,
    Stale,
    Restored(usize),
}

impl Session {
    fn new() -> Self {
        Self {
            cache: LoaderSessionCache::new("editable-stdlib"),
            store: NeplMetaArtifactStore::new(),
        }
    }

    fn load(&mut self, main: &str, dep: &str, expected: Lookup) -> LoadResult {
        let mut lookups = Vec::new();
        let mut loader = Loader::new(ROOT.into());
        let loaded = loader
            .load_inline_with_provider_and_cache_materializing_nepl_meta_edge_probes(
                ENTRY.into(),
                main.to_owned(),
                &mut |path| {
                    assert!(path.ends_with("dep.nepl"));
                    Ok(dep.to_owned())
                },
                &mut self.cache,
                &mut |probe| {
                    let envelope =
                        nepl_meta_artifact_pre_typecheck_envelope_for_module_surface_with_source_identity(
                            TARGET, PROFILE, None, Some(probe.dependency_public_surface_hash),
                            probe.target_source_key_hash, probe.target_source_capability_policy_set_hash,
                            &probe.target_module_surface,
                        );
                    let projected = self.store.materializer_import_public_surface_pre_typecheck_edge_probe_mvp(
                        &probe.target_module_path, envelope, probe.import_clause.as_ref(),
                    );
                    lookups.push(match &projected {
                        Ok(table) => Lookup::Restored(
                            table.entries.iter().filter(|entry| entry.name == "pick").count(),
                        ),
                        Err(NeplMetaArtifactStoreReject::MissingArtifact { .. }) => Lookup::Missing,
                        Err(NeplMetaArtifactStoreReject::Compatibility(
                            NeplMetaArtifactCompatibilityReject::SourceKey,
                        )) => Lookup::Stale,
                        Err(reason) => panic!("unexpected rejection: {reason:?}"),
                    });
                    projected.ok()
                },
            )
            .unwrap();
        let restored = matches!(expected, Lookup::Restored(_));
        assert_eq!(lookups, [expected], "{main}\n{dep}");
        assert_eq!(
            loaded.materialized_public_surfaces.len(),
            usize::from(restored)
        );
        loaded
    }

    fn save(&mut self, dep: &str, probe: &NeplMetaDependencyEdgePreTypecheckProbe) -> u64 {
        let loaded = Loader::new(ROOT.into())
            .load_inline(PathBuf::from(&probe.target_module_path), dep.to_owned())
            .unwrap();
        assert_eq!(
            loaded.module_surface.as_ref(),
            Some(&probe.target_module_surface)
        );
        let artifact = compile_nepl_meta_artifact_with_source_identity(
            loaded.module,
            Some(&loaded.source_map),
            CompileOptions {
                target: Some(TARGET),
                profile: Some(PROFILE),
                verbose: false,
                test_mode: false,
            },
            Some(probe.dependency_public_surface_hash),
            Some(&probe.target_module_surface),
            None,
            probe.target_source_key_hash,
            probe.target_source_capability_policy_set_hash,
        )
        .unwrap();
        let hash = artifact.public_surface().stable_hash;
        self.store.store(artifact).unwrap();
        hash
    }
}

/// 通常の呼び出しは HIR の関数定義、復元した呼び出しはリンク用の名前から
/// 実際に選択された宣言を特定する。失敗時は型検査の診断コードを比較する。
fn selection(loaded: &LoadResult) -> Result<(String, String), Vec<&'static str>> {
    let checked = typecheck_with_materialized_public_surfaces(
        &loaded.module,
        TARGET,
        PROFILE,
        Some(&loaded.source_map),
        &loaded.materialized_public_surfaces,
    );
    let errors: Vec<_> = checked
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.as_str())
        .collect();
    if !errors.is_empty() {
        return Err(errors);
    }
    let hir = checked.module.unwrap();
    let run = hir
        .functions
        .iter()
        .find(|f| f.origin_name == "run")
        .unwrap();
    let HirBody::Block(block) = &run.body else {
        panic!()
    };
    let HirExprKind::Call {
        callee: FuncRef::User(symbol, _, _),
        ..
    } = &block.lines[0].expr.kind
    else {
        panic!("expected a direct call: {block:?}")
    };
    if let Some(input) = loaded.materialized_public_surfaces.first() {
        assert!(!hir.functions.iter().any(|f| f.origin_name == "pick"));
        for entry in &input.table.entries {
            let PublicSurfaceShape::Callable(callable) = &entry.surface else {
                continue;
            };
            let link = callable.link_symbol.as_ref().unwrap();
            if materialized_callable_symbol_for_link_symbol(link) == *symbol {
                let PublicTypeTerm::Function { params, result, .. } = &callable.ty else {
                    panic!()
                };
                let name = |ty: &PublicTypeTerm| match ty {
                    PublicTypeTerm::I32 => "i32".to_owned(),
                    PublicTypeTerm::Bool => "bool".to_owned(),
                    other => panic!("unexpected type {other:?}"),
                };
                return Ok((name(&params[0]), name(result)));
            }
        }
        panic!("no matching link symbol {symbol}");
    }
    let selected = hir.functions.iter().find(|f| f.name == *symbol).unwrap();
    Ok((
        checked.types.type_to_string(selected.params[0].ty),
        checked.types.type_to_string(selected.result),
    ))
}

fn uncached(main: &str, dep: &str) -> LoadResult {
    Loader::new(ROOT.into())
        .load_inline_with_provider(ENTRY.into(), main.to_owned(), &mut |path| {
            assert!(path.ends_with("dep.nepl"));
            Ok(dep.to_owned())
        })
        .unwrap()
}

fn caller(import: &str, arg: &str, result: &str) -> String {
    format!("#no_prelude\n#import \"dep\" as {import}\nfn run %fn void {result} \\void:\n    pick {arg}\n")
}

#[test]
fn public_overload_edits_refresh_both_open_and_selective_imports() {
    let base = "#no_prelude\npub fn pick %fn i32 i32 \\x: x\nfn helper %fn void i32 \\void: 1\n";
    let added = format!("{base}pub fn pick %fn bool bool \\x: x\n");
    let changed = format!("{base}pub fn pick %fn bool i32 \\x: 2\n");
    for import in ["*", "{ pick }"] {
        let mut session = Session::new();
        let integer = caller(import, "1", "i32");
        let boolean = caller(import, "true", "bool");
        let converted = caller(import, "true", "i32");
        let mut hashes = Vec::new();
        for (dep, count, expected) in [
            (base, 1, None),
            (&added, 2, Some("bool")),
            (&changed, 2, Some("i32")),
            (base, 1, None),
        ] {
            let lookup = if hashes.is_empty() {
                Lookup::Missing
            } else {
                Lookup::Stale
            };
            let fallback = session.load(&integer, dep, lookup);
            assert_eq!(selection(&fallback), selection(&uncached(&integer, dep)));
            hashes.push(session.save(dep, &fallback.nepl_meta_edge_probes[0]));
            for (main, valid) in [
                (&integer, true),
                (&boolean, expected == Some("bool")),
                (&converted, expected == Some("i32")),
            ] {
                let cold = selection(&uncached(main, dep));
                assert_eq!(cold.is_ok(), valid, "{main}\n{dep}\n{cold:?}");
                let restored = session.load(main, dep, Lookup::Restored(count));
                assert_eq!(selection(&restored), cold, "{main}\n{dep}");
            }
        }
        assert_ne!(hashes[0], hashes[1]);
        assert_ne!(hashes[1], hashes[2]);
        assert_eq!(hashes[0], hashes[3]);
    }
}

#[test]
fn private_body_edit_keeps_public_candidates_and_comment_edit_reuses_them() {
    let dep = r#"#no_prelude
pub fn pick %fn i32 i32 \x: x
pub fn pick %fn i32 bool \x: true
fn pick %fn bool bool \x: x
fn helper %fn void i32 \void: 3
pub fn other %fn void i32 \void: 7
"#;
    let main = caller("{ pick }", "1", "i32");
    let mut session = Session::new();
    let source = session.load(&main, dep, Lookup::Missing);
    let original = &source.nepl_meta_edge_probes[0];
    let hash = session.save(dep, original);
    let first = session.load(&main, dep, Lookup::Restored(2));
    assert_eq!(selection(&first), Ok(("i32".into(), "i32".into())));

    let edited = dep.replace("void: 3", "void: 4");
    let fallback = session.load(&main, &edited, Lookup::Stale);
    let probe = &fallback.nepl_meta_edge_probes[0];
    assert_ne!(
        probe.target_source_key_hash,
        original.target_source_key_hash
    );
    assert_eq!(
        probe.dependency_public_surface_hash,
        original.dependency_public_surface_hash
    );
    assert_eq!(session.save(&edited, probe), hash);

    let commented = format!("// 説明文\n{edited}");
    for (arg, result, valid) in [
        ("2", "i32", true),
        ("2", "bool", true),
        ("true", "bool", false),
    ] {
        let main = caller("{ pick }", arg, result);
        let loaded = session.load(&main, &commented, Lookup::Restored(2));
        let entries = &loaded.materialized_public_surfaces[0].table.entries;
        assert!(entries.iter().all(|entry| entry.name == "pick"));
        let cold = selection(&uncached(&main, &commented));
        assert_eq!(cold.is_ok(), valid, "{main}\n{cold:?}");
        assert_eq!(selection(&loaded), cold, "{main}");
    }
    assert_eq!(session.store.len(), 1);
    assert_eq!(session.store.stats().stores, 2);
}

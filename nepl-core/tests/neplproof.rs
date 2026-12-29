//! 別のコンパイルで保存した .neplproof を読み込み、再検査の範囲と実行結果を照合する。

use nepl_core::diagnostic::Diagnostic;
use nepl_core::diagnostic_codes::{
    DiagnosticCode, ResourceCellDiagnosticCode, ResourceDiagnosticCode,
};
use nepl_core::loader::Loader;
use nepl_core::resource::{
    ResourceSummaryProofArtifact as Proof,
    ResourceSummaryProofArtifactCompatibilityReject as Reject, ResourceSummaryValueCache as Cache,
};
use nepl_core::{
    compile_module_with_source_map_artifact_options_and_dependency_public_surface_hash_resource_summary_value_cache_and_neplproof as compile,
    BuildProfile, CompilationArtifact, CompileOptions, CompileTarget, CoreError,
    ResourceSummaryProofArtifactCacheOptions as Options,
    ResourceSummaryProofArtifactPreseedReport as Report,
};
use std::path::Path;

const ARITHMETIC: &str = r#"#entry main
#no_prelude
#import "core/math/i32/arith" as *
fn seed %fn i32 i32 \x: add x 7
fn mid %fn i32 i32 \x: add seed x 9
fn sibling %fn i32 i32 \x: add x 17
fn main %fn void i32 \void: add mid 2 sibling 3
"#;

const OWNERSHIP: &str = r#"#entry main
#no_prelude
#import "core/math/i32/arith" as *
struct Ticket:
    value %i32
fn consume %fn Ticket i32 \t: 11
fn main %fn void i32 \void:
    let x Ticket 7
    let first consume x
    add first 1
"#;

enum Mode<'a> {
    Off,
    Record,
    Restore(&'a [u8]),
}

struct Run {
    result: Result<CompilationArtifact, CoreError>,
    cache: Cache,
    report: Option<Report>,
}

impl Run {
    fn compiled(&self) -> &CompilationArtifact {
        self.result.as_ref().unwrap()
    }

    fn proof(&self) -> Proof {
        let header = self.compiled().resource_summary_proof_header.unwrap();
        self.cache.export_neplproof_artifact(header)
    }

    fn errors(&self) -> &[Diagnostic] {
        match &self.result {
            Err(CoreError::Diagnostics(errors)) => errors,
            _ => panic!("expected a diagnostic"),
        }
    }

    fn assert_rechecked(&self, count: usize) {
        let stats = self.cache.stats();
        assert_eq!(stats.resource_initialized_function_checks, count);
        assert_eq!(
            count
                + stats.resource_summary_value_initialized_function_check_plan_skip_functions
                + stats.resource_summary_value_initialized_function_check_replay_hit_functions,
            stats.resource_static_function_count,
        );
    }
}

fn run(source: &str, mode: Mode<'_>) -> Run {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../stdlib");
    let loaded = Loader::new(root)
        .load_inline("/neplproof/main.nepl".into(), source.into())
        .unwrap();
    let mut cache = Cache::new();
    let mut report = None;
    let options = match mode {
        Mode::Restore(bytes) => Options::preseed_bytes_with_report(bytes, None, &mut report),
        _ => Options::none(),
    };
    let result = compile(
        loaded.module,
        Some(&loaded.source_map),
        CompileOptions {
            target: Some(CompileTarget::Wasm),
            profile: Some(BuildProfile::Debug),
            verbose: false,
            test_mode: false,
        },
        Default::default(),
        None,
        (!matches!(mode, Mode::Off)).then_some(&mut cache),
        options,
    );
    Run {
        result,
        cache,
        report,
    }
}

fn execute(bytes: &[u8]) -> i32 {
    let engine = wasmi::Engine::default();
    let module = wasmi::Module::new(&engine, bytes).unwrap();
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
fn arithmetic_edits_recheck_the_changed_body_and_its_callers() {
    let recorded = run(ARITHMETIC, Mode::Record);
    recorded.assert_rechecked(5);
    let proof = recorded.proof();
    let bytes = proof.to_neplproof_bytes().unwrap();
    assert!(proof.counts().i32_scalar_return_facts_entries > 0);
    for (source, expected, checked, summaries) in [
        (ARITHMETIC.to_owned(), 38, 0, 0),
        (
            ARITHMETIC.replace("fn seed", "// コメント\nfn seed"),
            38,
            0,
            0,
        ),
        (ARITHMETIC.replace("add x 7", "add x 8"), 39, 3, 2),
        (
            ARITHMETIC.replace("add x 7", "add x 2147483647"),
            i32::MAX.wrapping_add(31),
            3,
            2,
        ),
        (ARITHMETIC.replace("add x 17", "add x 18"), 39, 2, 1),
        (ARITHMETIC.replace("add x 7", "sub x 7"), 24, 4, 3),
    ] {
        let restored = run(&source, Mode::Restore(&bytes));
        let cold = run(&source, Mode::Off);
        assert_eq!(
            restored.report.unwrap().usable_entries(),
            proof.counts().total_entries()
        );
        assert_eq!(restored.proof().header(), proof.header());
        assert_eq!(restored.compiled().wasm, cold.compiled().wasm);
        assert_eq!(execute(&restored.compiled().wasm), expected);
        restored.assert_rechecked(checked);
        assert_eq!(
            restored
                .cache
                .stats()
                .resource_i32_scalar_summary_recomputations,
            summaries
        );
        let updated = restored.proof().to_neplproof_bytes().unwrap();
        let repeated = run(&source, Mode::Restore(&updated));
        assert_eq!(repeated.compiled().wasm, cold.compiled().wasm);
        repeated.assert_rechecked(0);
    }
}

#[test]
fn independent_import_order_does_not_invalidate_the_policy_set() {
    let arithmetic = "#import \"core/math/i32/arith\" as *";
    let comparison = "#import \"core/math/i32/compare\" as *";
    let first = ARITHMETIC.replace(arithmetic, &format!("{arithmetic}\n{comparison}"));
    let second = ARITHMETIC.replace(arithmetic, &format!("{comparison}\n{arithmetic}"));
    let proof = run(&first, Mode::Record).proof();
    let bytes = proof.to_neplproof_bytes().unwrap();
    let restored = run(&second, Mode::Restore(&bytes));
    assert_eq!(restored.proof().header(), proof.header());
    assert!(restored.report.unwrap().has_usable_entries());
    restored.assert_rechecked(0);
    assert_eq!(
        restored.compiled().wasm,
        run(&second, Mode::Off).compiled().wasm
    );
}

#[test]
fn a_previous_success_cannot_hide_a_move_or_change_its_location() {
    let proof = run(OWNERSHIP, Mode::Record).proof();
    let bytes = proof.to_neplproof_bytes().unwrap();
    let moved = OWNERSHIP.replace("add first 1", "add first consume x");
    for source in [moved.clone(), format!("// 移動位置をずらす\n{moved}")] {
        let cold = run(&source, Mode::Off);
        let restored = run(&source, Mode::Restore(&bytes));
        assert!(restored.report.unwrap().has_usable_entries());
        assert_eq!(restored.errors(), cold.errors());
        assert!(restored.errors().iter().any(|error| error.code
            == DiagnosticCode::Resource(ResourceDiagnosticCode::Cell(
                ResourceCellDiagnosticCode::Moved
            ),)));
        restored.assert_rechecked(1);
    }
}

#[test]
fn obsolete_initialization_rules_recheck_even_identical_functions() {
    // NEPLg2 0.1.0 の resource-summary-proof-v13 は旧規則で初期化範囲を検査する。
    const V13_COMPILER_IDENTITY: u64 = 14_261_719_136_174_098_981;
    let recorded = run(ARITHMETIC, Mode::Record);
    let proof = recorded.proof();
    assert!(proof.counts().initialized_function_check_entries > 0);
    let mut header = proof.header();
    header.compiler_identity_hash = V13_COMPILER_IDENTITY;
    let stale = Proof::new(header, proof.snapshot().clone());
    let mut cache = Cache::new();
    assert_eq!(
        cache.preseed_neplproof_artifact(&stale, proof.header()),
        Err(Reject::CompilerIdentity)
    );
    assert_eq!(cache.export_neplproof_snapshot().counts().total_entries(), 0);
    let bytes = stale.to_neplproof_bytes().unwrap();
    let restored = run(ARITHMETIC, Mode::Restore(&bytes));
    let report = restored.report.unwrap();
    assert_eq!(report.compatibility_reject, Some(Reject::CompilerIdentity));
    assert_eq!(report.accepted_entries, 0);
    restored.assert_rechecked(recorded.cache.stats().resource_static_function_count);
    assert_eq!(restored.compiled().wasm, recorded.compiled().wasm);
}

#[test]
fn incompatible_proof_rules_reject_every_entry_before_rechecking() {
    // NEPLg2 0.1.0 の resource-summary-proof-v6 が書き出したヘッダーの値。
    const V6_COMPILER_IDENTITY: u64 = 9_763_091_488_365_211_429;
    let recorded = run(OWNERSHIP, Mode::Record);
    let proof = recorded.proof();
    let moved = OWNERSHIP.replace("add first 1", "add first consume x");
    let cold = run(&moved, Mode::Off);
    for reject in [
        Reject::CompilerIdentity,
        Reject::PrivateEffectPolicy,
        Reject::SourceCapabilityPolicySet,
        Reject::DependencyPublicSurface,
    ] {
        let mut header = proof.header();
        match reject {
            Reject::CompilerIdentity => header.compiler_identity_hash = V6_COMPILER_IDENTITY,
            Reject::PrivateEffectPolicy => {
                *header.private_effect_policy_hash.as_mut().unwrap() ^= 1
            }
            Reject::SourceCapabilityPolicySet => {
                *header.source_capability_policy_set_hash.as_mut().unwrap() ^= 1
            }
            Reject::DependencyPublicSurface => header.dependency_public_surface_hash = Some(7),
            _ => unreachable!(),
        }
        let stale = Proof::new(header, proof.snapshot().clone())
            .to_neplproof_bytes()
            .unwrap();
        let restored = run(&moved, Mode::Restore(&stale));
        let report = restored.report.unwrap();
        assert_eq!(report.compatibility_reject, Some(reject));
        assert_eq!(report.accepted_entries, 0);
        assert_eq!(restored.errors(), cold.errors());
        restored.assert_rechecked(recorded.cache.stats().resource_static_function_count);
    }
}

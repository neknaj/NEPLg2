//! 同じビルドで検査した標準ライブラリを、通常の WASI コンパイルで再利用する。
//! 外部 proof、前の入力、セッションの世代は保持しない。

use std::path::Path;

use nepl_core::ast::Module;
use nepl_core::error::CoreError;
use nepl_core::loader::Loader;
use nepl_core::resource::ResourceSummaryValueCache;
use nepl_core::{
    compile_module_with_source_map_and_artifact_options,
    compile_module_with_source_map_artifact_options_and_dependency_public_surface_hash_resource_summary_value_cache_and_neplproof as compile_with_checks,
    BuildProfile, CompilationArtifact, CompilationArtifactOptions, CompileOptions, CompileTarget,
    ResourceSummaryProofArtifactCacheOptions,
};

mod distribution {
    include!(concat!(env!("OUT_DIR"), "/stdlib_checks.rs"));
}

/// 入口と依存先の読み込みを終えた後、実際に復元した標準ライブラリがある場合だけ照合する。
pub(crate) fn compile(
    loader: &Loader,
    root: &Path,
    module: Module,
    target: CompileTarget,
    options: CompileOptions,
    artifacts: CompilationArtifactOptions,
) -> Result<CompilationArtifact, CoreError> {
    let sources = Some(loader.source_map());
    let checks = match options.profile.unwrap_or_else(BuildProfile::default_source_profile) {
        BuildProfile::Debug => distribution::STDLIB_DEBUG_CHECKS,
        BuildProfile::Release => distribution::STDLIB_CHECKS,
    };
    let eligible = target == CompileTarget::Wasi
        && !checks.is_empty()
        && !options.test_mode
        && loader.bundled_analysis_stats().modules > 0
        && std::env::var_os("NEPL_DISABLE_BUNDLED_CHECKS").is_none();
    let Some(hash) = distribution::STDLIB_CONTENT_HASH.filter(|_| eligible) else {
        return compile_module_with_source_map_and_artifact_options(module, sources, options, artifacts);
    };
    let stage = super::cli_stage_start();
    let mut cache = ResourceSummaryValueCache::new();
    cache.disable_stable_entry_collection();
    cache.install_bundled_initialized_checks_for_stdlib_root(
        checks, distribution::bundled_check_source, root,
    );
    let mut proof = ResourceSummaryProofArtifactCacheOptions::none();
    proof.stdlib_content_hash = Some(hash);
    let dependencies = loader.loaded_dependency_snapshot_hash();
    super::cli_stage_finish("bundled_check_setup", stage);
    let verbose = options.verbose;
    let artifact = compile_with_checks(
        module, sources, options, artifacts, Some(dependencies), Some(&mut cache), proof,
    );
    if verbose {
        let stats = cache.stats();
        eprintln!(
            "DEBUG: stdlib initialized checks={}, ops={}",
            stats.resource_initialized_bundled_functions, stats.resource_initialized_bundled_ops,
        );
    }
    artifact
}

#[cfg(test)]
mod tests {
    use super::distribution::*;
    use super::*;

    #[test]
    fn provider_contains_only_checked_distribution_sources() {
        assert_eq!(bundled_check_source("/other/std/stdio.nepl"), None);
        assert_eq!(bundled_check_source("/stdlib/../examples/helloworld.nepl"), None);
        assert_eq!(bundled_check_source("std/stdio.nepl"), None);
        if STDLIB_CHECKS.is_empty() && STDLIB_DEBUG_CHECKS.is_empty() {
            assert_eq!(STDLIB_CONTENT_HASH, None);
            assert_eq!(bundled_check_source("/stdlib/std/stdio.nepl"), None);
            return;
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../stdlib");
        let mut paths = std::collections::BTreeSet::new();
        for checks in [STDLIB_DEBUG_CHECKS, STDLIB_CHECKS] {
            if !checks.is_empty() {
                paths.extend(ResourceSummaryValueCache::bundled_initialized_check_paths(checks).unwrap());
            }
        }
        assert!(STDLIB_CONTENT_HASH.is_some() && !paths.is_empty());
        for path in paths {
            let relative = path.strip_prefix("/stdlib/").unwrap();
            let file = std::fs::read_to_string(root.join(relative)).unwrap();
            assert_eq!(bundled_check_source(&path), Some(file.as_str()), "{path}");
        }
    }
}

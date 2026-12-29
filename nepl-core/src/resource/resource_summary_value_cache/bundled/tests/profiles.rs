use super::*;
use crate::compiler::BuildProfile::{Debug, Release};

const CONDITIONAL: &str = r#"#if[profile=debug]
pub fn sample %fn void i32 \void:
    19
#if[profile=release]
pub fn sample %fn void i32 \void:
    31
"#;

fn conditional_source(path: &str) -> Option<&'static str> {
    (path == PATH).then_some(CONDITIONAL)
}

fn produce(library: &LoadResult, profile: BuildProfile) -> &'static [u8] {
    let data = ResourceSummaryValueCache::build_bundled_initialized_check_units_with_profile(
        [("sample", &library.module, &library.source_map)],
        7,
        profile,
        |_, error, _| panic!("{error}"),
    ).unwrap().expect("a validated library leaf");
    Box::leak(data.into_boxed_slice())
}

fn cold(
    cache: &mut ResourceSummaryValueCache,
    library: &str,
    profile: Option<BuildProfile>,
) -> (Vec<u8>, usize) {
    cache.clear();
    let wasm = compile_loaded_with_profile(cache, load(USER, library), 7, profile);
    (wasm, cache.stats().resource_initialized_bundled_functions)
}

#[test]
fn the_default_and_explicit_profiles_use_their_own_checked_definitions() {
    let library = load(DISTRIBUTION, CONDITIONAL);
    let debug = produce(&library, Debug);
    let release = produce(&library, Release);
    let mut cache = ResourceSummaryValueCache::new();
    cache.install_bundled_initialized_check_profiles(debug, release, conditional_source);
    assert!(!cache.has_bundled_initialized_checks());
    cache.disable_stable_entry_collection();
    let (default_wasm, _) = cold(&mut cache, CONDITIONAL, None);
    let (release_wasm, _) = cold(&mut cache, CONDITIONAL, Some(Release));
    assert_ne!(default_wasm, release_wasm);

    cache.install_bundled_initialized_check_profiles(debug, release, conditional_source);
    assert_eq!(cold(&mut cache, CONDITIONAL, None), (default_wasm.clone(), 1));
    assert!(matches!(&cache.bundled.installed.as_ref().unwrap().bundles,
        InstalledBundles::ByProfile {
            debug: ProfileData::Decoded(Some(_)),
            release: ProfileData::Pending(_),
        }
    ));
    assert_eq!(cold(&mut cache, CONDITIONAL, Some(Release)), (release_wasm, 1));
    assert_eq!(cold(&mut cache, CONDITIONAL, Some(Debug)), (default_wasm, 1));
    let edited = CONDITIONAL.replace("19", "20");
    assert_eq!(cold(&mut cache, &edited, Some(Debug)).1, 0);
    cache.install_bundled_initialized_check_profiles(&[], &[], conditional_source);
    assert!(!cache.has_bundled_initialized_checks());
}

#[test]
fn matching_bodies_cannot_cross_profiles_even_with_a_swapped_header() {
    let library = load(DISTRIBUTION, LIB);
    let debug = produce(&library, Debug);
    let release = produce(&library, Release);
    assert_eq!(release, build());
    let mut cache = ResourceSummaryValueCache::new();
    cache.disable_stable_entry_collection();
    cache.install_bundled_initialized_check_profiles(release, debug, source);
    for (profile, wrong) in [(Debug, release), (Release, debug)] {
        assert_eq!(cold(&mut cache, LIB, Some(profile)).1, 0);
        let ns = ResourceSummaryCacheNamespaceKey::new(CompileTarget::Wasi, profile, false, 18, Some(24));
        let bundle = Bundle::decode(wrong).unwrap();
        let mut header = ns.resource_summary_proof_header(None, Some(7));
        header.profile_hash = bundle.profile;
        assert!(!bundle.accepts(&ns, header));
    }
    cache.install_bundled_initialized_checks(debug, source);
    assert_eq!(cold(&mut cache, LIB, Some(Release)).1, 0);
    assert_eq!(cold(&mut cache, LIB, None).1, 1);
}

#[test]
fn a_missing_or_damaged_profile_does_not_disable_the_other_one() {
    let library = load(DISTRIBUTION, LIB);
    let debug = produce(&library, Debug);
    let release = produce(&library, Release);
    let mut cache = ResourceSummaryValueCache::new();
    cache.disable_stable_entry_collection();
    for (left, right, hits) in [
        (&[][..], release, (0, 1)),
        (debug, &release[..9], (1, 0)),
        (&debug[..9], release, (0, 1)),
    ] {
        cache.install_bundled_initialized_check_profiles(left, right, source);
        assert_eq!(cold(&mut cache, LIB, Some(Debug)).1, hits.0);
        assert_eq!(cold(&mut cache, LIB, Some(Release)).1, hits.1);
    }
}

#[test]
fn a_diagnostic_in_one_profile_excludes_that_unit_only_in_that_profile() {
    let library = load(DISTRIBUTION, &CONDITIONAL.replace("31", "unknown_symbol"));
    let _ = produce(&library, Debug);
    let mut rejected = Vec::new();
    let bytes = ResourceSummaryValueCache::build_bundled_initialized_check_units_with_profile(
        [("sample", &library.module, &library.source_map)], 7, Release,
        |unit, error, _| {
            assert!(matches!(error, crate::error::CoreError::Diagnostics(_)));
            rejected.push(String::from(unit));
        },
    ).unwrap();
    assert_eq!(rejected, ["sample"]);
    assert!(bytes.is_none());
}

use alloc::boxed::Box;
use alloc::vec;
use std::path::{Path, PathBuf};

use crate::ast::Effect;
use crate::compiler::{
    compile_module_in_session, CompileOptions, PublicInterfaceArtifactInputs,
    ResourceSummaryProofArtifactCacheOptions, SessionCaches,
};
use crate::loader::{LoadResult, Loader, LoaderError};
use crate::resource::{
    check_resource_initialized_moves, EffectOp, Place, ResourceBlock, ResourceBlockId,
    ResourceCallTarget, ResourceDropPoint, ResourceDropPointPath, ResourceExprKind, ResourceId,
    ResourceOp, ResourceTerminator,
};
use crate::span::Span;

use super::*;

mod direct_calls;
mod native;
mod profiles;
mod scalar_memory;

const PATH: &str = "/stdlib/core/sample.nepl";
const LIB: &str = "pub fn sample %fn void i32 \\void:\n    19\n";
const DISTRIBUTION: &str = "#target std\n#no_prelude\n#import \"core/sample\" as *\n";
const USER: &str = "#entry main\n#target std\n#no_prelude\n#import \"core/sample\" as *\n\
fn main %fn void i32 \\void:\n    sample\n";

fn source(path: &str) -> Option<&'static str> {
    (path == PATH).then_some(LIB)
}

fn load(root: &str, library: &str) -> LoadResult {
    let mut loader = Loader::new(PathBuf::from("/stdlib"));
    loader.load_inline_with_provider(
        PathBuf::from("/user.nepl"),
        String::from(root),
        &mut |path| {
            if path == Path::new(PATH) {
                Ok(String::from(library))
            } else {
                Err(LoaderError::Io(String::from("unexpected dependency")))
            }
        },
    ).unwrap()
}

fn build() -> &'static [u8] {
    let library = load(DISTRIBUTION, LIB);
    let bytes = ResourceSummaryValueCache::build_bundled_initialized_checks(
        &library.module, &library.source_map, 7,
    ).expect("library validation").expect("a checked library leaf");
    Box::leak(bytes.into_boxed_slice())
}

#[test]
fn a_rejected_library_preserves_the_diagnostic_and_a_valid_empty_unit_has_no_record() {
    use crate::diagnostic::Severity;
    use crate::error::CoreError;

    let invalid = load(DISTRIBUTION, "pub fn sample %fn void i32 \\void:\n    true\n");
    let result = ResourceSummaryValueCache::build_bundled_initialized_checks(
        &invalid.module, &invalid.source_map, 7,
    );
    let Err(CoreError::Diagnostics(errors)) = result else {
        panic!("invalid library code must retain its compiler diagnostics");
    };
    assert!(errors.iter().any(|d| d.severity == Severity::Error
        && invalid.source_map.path(d.primary.span.file_id)
            .is_some_and(|path| canonical_path(path.as_str()) == PATH)));

    let valid = load("#target std\n#no_prelude\n", "");
    let result = ResourceSummaryValueCache::build_bundled_initialized_checks(
        &valid.module, &valid.source_map, 7,
    );
    assert_eq!(result.expect("empty library is valid"), None);
}

#[test]
fn only_independently_successful_units_contribute_in_either_order() {
    use crate::error::CoreError;

    let valid = load(DISTRIBUTION, LIB);
    let invalid = load(DISTRIBUTION,
        "pub fn sample %fn void i32 \\void:\n    31\nfn invalid %fn void bool \\void:\n    1\n");
    let empty = load("#target std\n#no_prelude\n", "");
    let mut other = Loader::new(PathBuf::from("/stdlib"));
    let flag = other.load_inline_with_provider(
        PathBuf::from("/user.nepl"),
        String::from("#target std\n#no_prelude\n#import \"core/flag\" as *\n"),
        &mut |_| Ok(String::from("pub fn flag %fn void bool \\void:\n    true\n")),
    ).unwrap();
    let ordered = [("valid", &valid), ("failed", &invalid), ("other", &flag), ("empty", &empty)];
    let mut previous = None;
    for indices in [[0, 1, 2, 3, 0], [1, 0, 0, 3, 2], [2, 3, 0, 0, 1]] {
        let mut rejected = Vec::new();
        let units = indices.into_iter().map(|index| {
            let (name, unit) = ordered[index];
            (name, &unit.module, &unit.source_map)
        });
        let bytes = ResourceSummaryValueCache::build_bundled_initialized_check_units(
            units, 7, |name, error, sources| {
                assert!(matches!(error, CoreError::Diagnostics(_)));
                assert!(core::ptr::eq(sources, &invalid.source_map));
                rejected.push(String::from(name));
            },
        ).expect("the other units are independent").expect("two valid library leaves");
        assert_eq!(rejected, ["failed"]);
        let bundle = Bundle::decode(&bytes).unwrap();
        assert_eq!(bundle.files[PATH].records.len(), 1);
        assert_eq!(bundle.files["/stdlib/core/flag.nepl"].records.len(), 1);
        if let Some(expected) = previous.replace(bytes) {
            assert_eq!(previous.as_ref().unwrap(), &expected);
        }
    }
}

#[test]
fn a_changed_source_with_the_same_span_is_excluded_even_if_it_appears_twice() {
    let first = load(DISTRIBUTION, LIB);
    let second = load(DISTRIBUTION, &LIB.replace("19", "20"));
    for order in [[&first, &second, &first], [&second, &first, &second]] {
        let units = order.map(|unit| ("sample", &unit.module, &unit.source_map));
        let bytes = ResourceSummaryValueCache::build_bundled_initialized_check_units(
            units, 7, |_, error, _| panic!("unexpected check error {error:?}"),
        ).unwrap();
        assert!(bytes.is_none());
    }
}

fn compile(
    cache: &mut ResourceSummaryValueCache,
    library: &str,
    stdlib: u64,
) -> Vec<u8> {
    compile_loaded(cache, load(USER, library), stdlib)
}

fn compile_loaded(
    cache: &mut ResourceSummaryValueCache,
    loaded: LoadResult,
    stdlib: u64,
) -> Vec<u8> {
    compile_loaded_with_profile(cache, loaded, stdlib, Some(BuildProfile::Release))
}

fn compile_loaded_with_profile(
    cache: &mut ResourceSummaryValueCache,
    loaded: LoadResult,
    stdlib: u64,
    profile: Option<BuildProfile>,
) -> Vec<u8> {
    let mut proof = ResourceSummaryProofArtifactCacheOptions::none();
    proof.stdlib_content_hash = Some(stdlib);
    compile_module_in_session(
        loaded.module,
        Some(&loaded.source_map),
        CompileOptions { profile, ..Default::default() },
        Default::default(),
        PublicInterfaceArtifactInputs::new(Some(91), None, &[]),
        proof,
        SessionCaches { resources: Some(cache), ..Default::default() },
    ).unwrap().wasm
}

#[test]
fn cold_compile_reuses_only_checked_library_code() {
    let bytes = build();
    let mut cache = ResourceSummaryValueCache::new();
    cache.install_bundled_initialized_checks(bytes, source);
    assert!(!cache.has_bundled_initialized_checks());
    cache.disable_stable_entry_collection();
    let plain = compile(&mut cache, LIB, 7);
    let count = cache.stats().resource_initialized_function_checks;
    cache.clear();
    cache.install_bundled_initialized_checks(bytes, source);
    assert_eq!(compile(&mut cache, LIB, 7), plain);
    assert_eq!(cache.stats().resource_initialized_bundled_functions, 1);
    assert_eq!(cache.stats().resource_initialized_function_checks + 1, count);
    assert!(cache.stats().resource_initialized_function_checks > 0);
    assert_eq!(cache.export_neplproof_snapshot().counts().total_entries(), 0);
    cache.clear();
    assert_eq!(compile(&mut cache, LIB, 8), plain);
    assert_eq!(cache.stats().resource_initialized_bundled_functions, 0);
    assert_eq!(cache.stats().resource_initialized_function_checks, count);
    cache.clear();
    let changed = compile(&mut cache, &LIB.replace("19", "20"), 7);
    assert_ne!(changed, plain);
    assert_eq!(cache.stats().resource_initialized_bundled_functions, 0);
    assert_eq!(cache.stats().resource_initialized_function_checks, count);
    cache.clear();
    let InstalledBundles::Single(bundle) = &mut cache.bundled.installed.as_mut().unwrap().bundles
    else { panic!("expected one installed bundle") };
    bundle.compiler ^= 1;
    assert_eq!(compile(&mut cache, LIB, 7), plain);
    assert_eq!(cache.stats().resource_initialized_bundled_functions, 0);
    assert_eq!(cache.stats().resource_initialized_function_checks, count);
}

#[test]
fn incomplete_and_corrupt_data_restore_the_normal_checks() {
    let bytes = build();
    let mut corrupt = bytes.to_vec();
    *corrupt.last_mut().unwrap() ^= 1;
    let mut cache = ResourceSummaryValueCache::new();
    cache.disable_stable_entry_collection();
    for data in [b"" as &[u8], &bytes[..bytes.len() - 1], Box::leak(corrupt.into_boxed_slice())] {
        cache.clear();
        cache.install_bundled_initialized_checks(bytes, source);
        cache.install_bundled_initialized_checks(data, source);
        assert!(!cache.has_bundled_initialized_checks());
        compile(&mut cache, LIB, 7);
        assert_eq!(cache.stats().resource_initialized_bundled_functions, 0);
        assert!(cache.stats().resource_initialized_function_checks >= 2);
    }
}

#[test]
fn input_scope_tracks_target_profile_test_mode_and_resolved_imports() {
    let bundle = Bundle::decode(build()).unwrap();
    let accepts = |target, profile, test| {
        let ns = ResourceSummaryCacheNamespaceKey::new(target, profile, test, 18, Some(24));
        bundle.accepts(&ns, ns.resource_summary_proof_header(None, Some(7)))
    };
    assert!(accepts(CompileTarget::Wasi, BuildProfile::Release, false));
    assert!(!accepts(CompileTarget::Wasm, BuildProfile::Release, false));
    assert!(!accepts(CompileTarget::Wasi, BuildProfile::Debug, false));
    assert!(!accepts(CompileTarget::Wasi, BuildProfile::Release, true));
    let missing = ResourceSummaryCacheNamespaceKey::new(
        CompileTarget::Wasi, BuildProfile::Release, false, 18, None,
    );
    assert!(!bundle.accepts(&missing, missing.resource_summary_proof_header(None, Some(7))));
    let mut map = SourceMap::new();
    let user = map.add("/main.nepl", String::from(USER));
    let library = map.add(PATH, String::from(LIB));
    assert!(bundle.match_files(source, &LibraryRoot::Virtual, &map, user).is_some());
    assert!(bundle.match_files(source, &LibraryRoot::Virtual, &map, library).is_none());
    map.record_import(library, "./dependency", String::from("/stdlib/core/other.nepl"));
    assert!(bundle.match_files(source, &LibraryRoot::Virtual, &map, user).is_none());
}

fn literal(types: &TypeCtx) -> ResourceFunction {
    let span = Span::new(FileId(0), 1, 9);
    let value = Place::temporary(ResourceId(0), types.i32());
    ResourceFunction {
        name: String::from("sample"),
        origin_name: String::from("sample"),
        type_params: Vec::new(),
        params: Vec::new(),
        result: types.i32(),
        effect: Effect::Pure,
        entry_block: ResourceBlockId(0),
        blocks: vec![ResourceBlock {
            id: ResourceBlockId(0),
            ops: vec![ResourceOp::Expr {
                kind: ResourceExprKind::LiteralI32(19),
                output: value.clone(),
                ty: types.i32(),
                span,
            }],
            terminator: ResourceTerminator::Return { value: Some(value), span },
            span,
        }],
        span,
    }
}

#[test]
fn leaf_witness_checks_types_ops_spans_and_call_dependencies() {
    let mut types = TypeCtx::new();
    let base = literal(&types);
    let witness = leaf::witness(&types, &base).unwrap();
    let mut changed = base.clone();
    changed.result = types.bool();
    assert_ne!(leaf::witness(&types, &changed).unwrap(), witness);
    changed = base.clone();
    if let ResourceOp::Expr { kind, .. } = &mut changed.blocks[0].ops[0] {
        *kind = ResourceExprKind::LiteralI32(20);
    }
    assert_ne!(leaf::witness(&types, &changed).unwrap(), witness);
    changed.blocks[0].span.file_id = FileId(4);
    assert!(leaf::witness(&types, &changed).is_none());
    changed = base.clone();
    changed.blocks[0].ops.push(ResourceOp::Call {
        output: Place::temporary(ResourceId(1), types.i32()),
        target: ResourceCallTarget::User {
            name: String::from("callee"),
            type_args: Vec::new(),
            scalar: None,
            non_owning_address_view: false,
        },
        args: Vec::new(),
        effect: EffectOp::Pure,
        span: base.span,
    });
    assert!(leaf::witness(&types, &changed).is_none());
    types.register_drop_impl_target(types.i32());
    assert!(leaf::witness(&types, &base).is_none());
}

#[test]
fn automatic_drops_and_ambiguous_declarations_cannot_be_replayed() {
    let types = TypeCtx::new();
    let mut map = SourceMap::new();
    map.add(PATH, String::from(LIB));
    let context = ResourceSummaryValueCacheContext::from_source_map(7, &map).unwrap();
    let mut module = ResourceModule {
        functions: vec![literal(&types)],
        entry: None,
        string_literals: Vec::new(),
    };
    let mut report = check_resource_initialized_moves(&module, &types);
    let records = |module: &ResourceModule, report: &crate::resource::ResourceCheckReport| {
        let declarations = BTreeSet::from([(0, 1, 9)]);
        producer::checked_files(&context, &map, module, &types, report, &declarations)
            .unwrap()[PATH].records.len()
    };
    assert_eq!(records(&module, &report), 1);
    report.functions[0].auto_drop_points.push(ResourceDropPoint {
        path: ResourceDropPointPath { block: ResourceBlockId(0), steps: Vec::new() },
        span: module.functions[0].span,
        auto_drops: Vec::new(),
    });
    assert_eq!(records(&module, &report), 0);
    report.functions[0].auto_drop_points.clear();
    module.functions.push(module.functions[0].clone());
    report.functions.push(report.functions[0].clone());
    assert_eq!(records(&module, &report), 0);
}

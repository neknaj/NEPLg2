use super::*;
use crate::effects::RawMemoryOp;
use crate::source_map::{SourceCapabilities, SourceCapabilitySpan, SourceCapabilityUseSite};
use std::fs;

const BASE_PATH: &str = "/stdlib/core/base.nepl";
const BASE: &str = "pub fn base %fn i32 i32 \\x: x\n";
const CALLER: &str = "#import \"./base\" as *\npub fn sample %fn void i32 \\void: base 19\n";

fn embedded(path: &str) -> Option<&'static str> {
    match path {
        PATH => Some(CALLER),
        BASE_PATH => Some(BASE),
        _ => None,
    }
}

fn distribution() -> &'static [u8] {
    let mut loader = Loader::new(PathBuf::from("/stdlib"));
    let loaded = loader.load_inline_with_provider(
        PathBuf::from("/library.nepl"),
        String::from(DISTRIBUTION),
        &mut |path| {
            embedded(&canonical_path(path.to_str().unwrap()))
                .map(String::from)
                .ok_or_else(|| LoaderError::Io(String::from("unexpected dependency")))
        },
    ).unwrap();
    let bytes = ResourceSummaryValueCache::build_bundled_initialized_checks(
        &loaded.module, &loaded.source_map, 7,
    ).unwrap().unwrap();
    Box::leak(bytes.into_boxed_slice())
}

fn install(root: &Path) {
    fs::create_dir_all(root.join("core")).unwrap();
    fs::write(root.join("core/base.nepl"), BASE).unwrap();
    fs::write(root.join("core/sample.nepl"), CALLER).unwrap();
}

fn program(root: &Path) -> LoadResult {
    Loader::new(root.to_path_buf()).load_inline(
        root.parent().unwrap().join("main.nepl"), String::from(USER),
    ).unwrap()
}

#[test]
fn a_relocated_library_reuses_the_checked_callee_and_its_caller() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("配布先");
    install(&root);
    let bytes = distribution();
    let paths = ResourceSummaryValueCache::bundled_initialized_check_paths(bytes).unwrap();
    assert_eq!(paths, [BASE_PATH, PATH]);
    assert!(ResourceSummaryValueCache::bundled_initialized_check_paths(&bytes[..9]).is_none());

    let mut cache = ResourceSummaryValueCache::new();
    cache.install_bundled_initialized_checks_for_stdlib_root(bytes, embedded, &root);
    assert!(!cache.has_bundled_initialized_checks());
    cache.disable_stable_entry_collection();
    let plain = compile_loaded(&mut cache, program(&root), 7);
    let original_checks = cache.stats().resource_initialized_function_checks;
    cache.clear();
    cache.install_bundled_initialized_checks_for_stdlib_root(
        bytes, embedded, &root.join("core").join(".."),
    );
    assert!(cache.has_bundled_initialized_checks());
    assert_eq!(compile_loaded(&mut cache, program(&root), 7), plain);
    assert_eq!(cache.stats().resource_initialized_bundled_functions, 2);
    assert_eq!(cache.stats().resource_initialized_function_checks + 2, original_checks);
    assert_eq!(cache.export_neplproof_snapshot().counts().total_entries(), 0);

    cache.clear();
    assert_eq!(compile_loaded(&mut cache, program(&root), 8), plain);
    assert_eq!(cache.stats().resource_initialized_bundled_functions, 0);
    cache.clear();
    fs::write(root.join("core/base.nepl"), BASE.replace(": x", ": 1")).unwrap();
    compile_loaded(&mut cache, program(&root), 7);
    assert_eq!(cache.stats().resource_initialized_bundled_functions, 0);
    cache.install_bundled_initialized_checks_for_stdlib_root(bytes, embedded, &root.join("missing"));
    assert!(!cache.has_bundled_initialized_checks());
}

#[test]
fn unrelated_roots_and_virtual_names_do_not_select_native_records() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let sibling = dir.path().join("library-copy");
    install(&root);
    install(&sibling);
    let bundle = Bundle::decode(distribution()).unwrap();
    let layout = LibraryRoot::native(&root).unwrap();
    let loaded = program(&sibling);
    let mut map = loaded.source_map;
    map.add(PATH, String::from(CALLER));
    let entry = loaded.module.root.span.file_id;
    let checked = bundle.match_files(embedded, &layout, &map, entry).unwrap();
    assert!(checked.iter().all(Option::is_none));
    let path = crate::loader::canonical_source_path(&root).unwrap();
    for relative in ["../library/core/base.nepl", "./core/base.nepl", "x/../core/base.nepl"] {
        let unresolved = path.join(relative);
        assert!(layout.key(unresolved.to_str().unwrap()).is_none());
    }
}

#[test]
fn native_imports_require_one_exact_file_and_the_original_capabilities() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    install(&root);
    let loaded = program(&root);
    let entry = loaded.module.root.span.file_id;
    let map = loaded.source_map;
    let bundle = Bundle::decode(distribution()).unwrap();
    let layout = LibraryRoot::native(&root).unwrap();
    let check = |map: &SourceMap| bundle.match_files(embedded, &layout, map, entry).is_some();
    assert!(check(&map));
    let [caller] = map.resolved_import(entry, "core/sample").unwrap() else { panic!() };
    let [base] = map.resolved_import(*caller, "./base").unwrap() else { panic!() };
    assert!(bundle.match_files(embedded, &layout, &map, *caller).is_none());
    assert!(bundle.match_files(|_| None, &layout, &map, entry).is_none());

    let mut missing = map.clone();
    missing.record_import(*caller, "./base", String::from(BASE_PATH));
    assert!(!check(&missing));
    let mut redirected = map.clone();
    redirected.record_import(*caller, "./base", String::from(map.path(*caller).unwrap().as_str()));
    assert!(!check(&redirected));
    let mut ambiguous = map.clone();
    ambiguous.add(map.path(*base).unwrap().clone(), String::from(BASE));
    assert!(!check(&ambiguous));

    let mut altered = map.clone();
    let mut caps = SourceCapabilities::none();
    caps.insert_use_site(SourceCapabilityUseSite::RawMemoryOperationBoundary {
        operation: RawMemoryOp::Load,
        span: SourceCapabilitySpan::from_span(Span::new(*base, 1, 3)),
    });
    altered.set_capabilities(*base, caps);
    assert!(!check(&altered));
}

#[cfg(unix)]
#[test]
fn an_import_resolved_outside_the_root_cannot_supply_the_dependency() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    fs::create_dir_all(root.join("core")).unwrap();
    fs::write(root.join("core/sample.nepl"), CALLER).unwrap();
    let external = dir.path().join("base.nepl");
    fs::write(&external, BASE).unwrap();
    std::os::unix::fs::symlink(&external, root.join("core/base.nepl")).unwrap();
    let loaded = program(&root);
    let bundle = Bundle::decode(distribution()).unwrap();
    let layout = LibraryRoot::native(&root).unwrap();
    assert!(bundle.match_files(
        embedded, &layout, &loaded.source_map, loaded.module.root.span.file_id,
    ).is_none());
}

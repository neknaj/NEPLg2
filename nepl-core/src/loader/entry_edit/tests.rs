use super::*;
use std::sync::OnceLock;

const MODE: EditMode = EditMode {
    profile: crate::BuildProfile::Release,
    test_mode: false,
    include_wat_comments: false,
};
const MAIN: &str = "C:/nepl-test/user/main.nepl";
const SIMPLE: &str = "#entry main\n#no_prelude\n#import \"facade\" as *\nfn main %fn void i32 \\void:\n    11\n";

fn loader() -> Loader {
    Loader::new(PathBuf::from("C:/nepl-test/stdlib"))
}

fn session() -> LoaderSessionCache {
    LoaderSessionCache::new_content_addressed_stdlib("bundle")
}

fn bundle(private: bool, reexport: bool) -> &'static Sources {
    static BASE: OnceLock<Sources> = OnceLock::new();
    static PRIVATE_EDIT: OnceLock<Sources> = OnceLock::new();
    static REEXPORT_EDIT: OnceLock<Sources> = OnceLock::new();
    let slot = if private { &PRIVATE_EDIT } else if reexport { &REEXPORT_EDIT } else { &BASE };
    slot.get_or_init(|| {
        let root = loader().stdlib_root;
        let facade = if reexport {
            "#import pub \"alt\" as *\n#import \"hidden\" as *\n"
        } else {
            "#import pub \"visible\" as *\n#import \"hidden\" as *\n"
        };
        let hidden = if private {
            "pub fn private_value %fn void i32 \\void:\n    222\n"
        } else {
            "pub fn private_value %fn void i32 \\void:\n    111\n"
        };
        [
            ("facade.nepl", facade),
            ("visible.nepl", "pub struct Box<.T>:\n    item %.T\n"),
            ("alt.nepl", "pub struct Box<.T,.U>:\n    first %.T\n    second %.U\n"),
            ("hidden.nepl", hidden),
            ("extra.nepl", "pub fn value %fn void i32 \\void:\n    1\n"),
            ("ops.nepl", "pub fn read %fn &Pair Item i32 fn i32 i32 \\item\\y: y\n"),
            ("cycle.nepl", "#include \"other\"\n"),
            ("other.nepl", "#include \"cycle\"\n"),
        ].into_iter().map(|(name, source)| (root.join(name), source)).collect()
    })
}

fn read<'a>(
    edits: &'a mut BundledEdits,
    cache: &mut LoaderSessionCache,
    sources: &'static Sources,
    text: &str,
    mode: EditMode,
) -> Cow<'a, LoadResult> {
    edits.load(
        &mut loader(), cache, sources, PathBuf::from(MAIN), text, mode,
        |path| LoaderError::Io(path_to_source_label(path)),
    ).unwrap()
}

fn compare_fresh(current: &LoadResult, text: &str, sources: &'static Sources) {
    let mut provider = |path: &PathBuf| {
        sources.get(path).map(|s| s.to_string())
            .ok_or_else(|| LoaderError::Io(path_to_source_label(path)))
    };
    let fresh = loader().load_inline_with_provider_and_cache(
        PathBuf::from(MAIN), text.to_string(), &mut provider, &mut session(),
    ).unwrap();
    assert_eq!(current.module, fresh.module);
    assert_eq!(current.module_surface, fresh.module_surface);
    assert!(current.source_map.resource_files().eq(fresh.source_map.resource_files()));
    for (id, _) in fresh.source_map.iter_paths() {
        assert_eq!(
            current.source_map.source_capability_policy_hash_for_file(id),
            fresh.source_map.source_capability_policy_hash_for_file(id),
        );
    }
}

#[test]
fn body_replacement_keeps_the_merged_block_and_matches_fresh_spans() {
    let mut edits = BundledEdits::default();
    let mut cache = session();
    let sources = bundle(false, false);
    let ptr = read(&mut edits, &mut cache, sources, SIMPLE, MODE).module.root.items.as_ptr();
    let before = cache.stats();
    for value in ["12", "123456", "9", "unknown_after_edit"] {
        let text = SIMPLE.replace("11", value);
        let current = read(&mut edits, &mut cache, sources, &text, MODE);
        assert_eq!(current.module.root.items.as_ptr(), ptr);
        assert_eq!(current.source_map.get(FileId(0)), Some(text.as_str()));
        compare_fresh(&current, &text, sources);
    }
    assert_eq!(edits.hits(), 4);
    assert_eq!(edits.stores(), 1);
    assert_eq!(edits.retained_files(), 4);
    assert_eq!(cache.stats().parsed_module_hits, before.parsed_module_hits);
    assert_eq!(cache.stats().arity_surface_hits, before.arity_surface_hits);
    assert_eq!(cache.stats().bundled_analysis.parsed, before.bundled_analysis.parsed + 4);
}

#[test]
fn declarations_import_order_and_configuration_are_part_of_the_revision() {
    let mut edits = BundledEdits::default();
    let mut cache = session();
    let sources = bundle(false, false);
    let first = String::from(SIMPLE) + "struct Local<.T>:\n    item %.T\n";
    let second = String::from(SIMPLE) + "struct Local<.T,.U>:\n    item %.T\n    extra %.U\n";
    let extra = "#import \"extra\" as *\n";
    let facade = "#import \"facade\" as *\n";
    let before = SIMPLE.replace(facade, &(String::from(extra) + facade));
    let after = SIMPLE.replace(facade, &(String::from(facade) + extra));
    for text in [&first, &second, &before, &after] {
        let current = read(&mut edits, &mut cache, sources, text, MODE);
        compare_fresh(&current, text, sources);
    }
    for mode in [
        EditMode { profile: crate::BuildProfile::Debug, ..MODE },
        MODE,
        EditMode { test_mode: true, ..MODE },
        MODE,
        EditMode { include_wat_comments: true, ..MODE },
        MODE,
    ] {
        let _ = read(&mut edits, &mut cache, sources, &after, mode);
    }
    cache.set_bundled_analysis_enabled(false);
    let _ = read(&mut edits, &mut cache, sources, &after, MODE);
    assert_eq!(edits.hits(), 0);
    assert_eq!(edits.stores(), 11);
}

#[test]
fn root_arity_reinterprets_the_same_merged_signature() {
    let mut edits = BundledEdits::default();
    let mut cache = session();
    let sources = bundle(false, false);
    for (arity, types) in [
        (1, "struct Pair<.T>:\n    a %.T\nstruct Item<.T>:\n    b %.T\n"),
        (2, "struct Pair<.T,.U>:\n    a %.T\n    b %.U\nstruct Item:\n    b %i32\n"),
    ] {
        let text = String::from("#no_prelude\n#import \"ops\" as @merge\n") + types;
        let loaded = read(&mut edits, &mut cache, sources, &text, MODE);
        compare_fresh(&loaded, &text, sources);
        let signature = loaded.module.root.items.iter().find_map(|item| match item {
            Stmt::FnDef(f) if f.name.name == "read" => Some(f.signature.as_unspanned()),
            _ => None,
        });
        let Some(TypeExpr::Function { params, .. }) = signature else {
            panic!("read must have a function type");
        };
        let TypeExpr::Reference(inner, _) = params[0].as_unspanned() else {
            panic!("read must borrow its first argument");
        };
        assert!(matches!(inner.as_unspanned(), TypeExpr::Apply(_, args) if args.len() == arity));
    }
    assert_eq!(edits.hits(), 0);
    assert_eq!(edits.retained_files(), 0);
}

#[test]
fn private_edits_and_reexports_replace_the_whole_dependency_graph() {
    let mut edits = BundledEdits::default();
    for sources in [bundle(false, false), bundle(true, false), bundle(false, true)] {
        let loaded = read(&mut edits, &mut session(), sources, SIMPLE, MODE);
        compare_fresh(&loaded, SIMPLE, sources);
    }
    assert_eq!(edits.hits(), 0);
    assert_eq!(edits.stores(), 3);
}

#[test]
fn ambiguous_layouts_and_large_inputs_release_the_previous_revision() {
    let mut edits = BundledEdits::default();
    let mut cache = session();
    let sources = bundle(false, false);
    let merged = SIMPLE.replace("as *", "as @merge");
    let included = SIMPLE.replace("#import \"facade\" as *", "#include \"extra\"");
    let interleaved = String::from(SIMPLE) + "#import \"extra\" as *\n";
    let large = String::from(SIMPLE) + "//" + &"x".repeat(MAX_ENTRY_BYTES);
    for text in [&merged, &included, &interleaved, &large] {
        let _ = read(&mut edits, &mut cache, sources, SIMPLE, MODE);
        let result = read(&mut edits, &mut cache, sources, text, MODE);
        compare_fresh(&result, text, sources);
        assert_eq!(edits.retained_files(), 0);
    }
    assert_eq!(edits.hits(), 0);
}

#[test]
fn failed_load_keeps_the_current_source_and_no_previous_revision() {
    let mut edits = BundledEdits::default();
    let mut cache = session();
    let sources = bundle(false, false);
    for text in [SIMPLE.replace("11", "\"open"), SIMPLE.replace("facade", "cycle")] {
        let _ = read(&mut edits, &mut cache, sources, SIMPLE, MODE);
        let mut current = loader();
        assert!(edits.load(
            &mut current, &mut cache, sources, PathBuf::from(MAIN), &text, MODE,
            |path| LoaderError::Io(path_to_source_label(path)),
        ).is_err());
        assert_eq!(current.source_map().get(FileId(0)), Some(text.as_str()));
        assert_eq!(edits.retained_files(), 0);
    }
}

#[cfg(target_has_atomic = "ptr")]
#[test]
fn a_shared_diagnostic_map_forces_reload_without_rewriting_text() {
    let mut edits = BundledEdits::default();
    let mut cache = session();
    let sources = bundle(false, false);
    let old = read(&mut edits, &mut cache, sources, SIMPLE, MODE).source_map.clone();
    let next = SIMPLE.replace("11", "22");
    let current = read(&mut edits, &mut cache, sources, &next, MODE);
    assert_eq!(current.source_map.get(FileId(0)), Some(next.as_str()));
    assert_eq!(old.get(FileId(0)), Some(SIMPLE));
    assert_eq!(edits.hits(), 0);
    assert_eq!(edits.stores(), 2);
}

#[derive(Clone)]
struct CountedText {
    text: &'static str,
    reads: alloc::rc::Rc<core::cell::Cell<usize>>,
}

impl CountedText {
    fn new(text: &'static str) -> Self {
        Self { text, reads: Default::default() }
    }
}

impl PartialEq for CountedText {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl OverlayText for CountedText {
    fn source(&self) -> String {
        self.reads.set(self.reads.get() + 1);
        self.text.to_string()
    }
}

fn read_overlay<'a>(
    edits: &'a mut BundledEdits<CountedText>,
    cache: &mut LoaderSessionCache,
    overlay: &BTreeMap<&Path, &CountedText>,
    text: &str,
) -> Result<Cow<'a, LoadResult>, LoaderError> {
    edits.load_with_overlay(
        &mut loader(), cache, bundle(false, false), overlay, PathBuf::from(MAIN), text, MODE,
        |path| LoaderError::Io(path_to_source_label(path)),
    )
}

#[test]
fn overlay_edits_do_not_transfer_unchanged_sources_or_the_entry_twice() {
    let mut edits = BundledEdits::default();
    let mut cache = session();
    let entry = CountedText::new("older saved entry");
    let other = CountedText::new("unrelated file");
    let facade = CountedText::new("#import pub \"facade\" as *\n#import \"./private\" as *\n");
    let private = CountedText::new("pub fn hidden %fn void i32 \\void:\n    8\n");
    let same = CountedText::new(private.text);
    let edited = CountedText::new("pub fn hidden %fn void i32 \\void:\n    9\n");
    let dependency = Path::new("C:/nepl-test/user/private.nepl");
    let mut files = BTreeMap::from([
        (Path::new(MAIN), &entry),
        (Path::new("C:/nepl-test/user/other.nepl"), &other),
        (Path::new("C:/nepl-test/user/public.nepl"), &facade),
        (dependency, &private),
    ]);
    let root = SIMPLE.replace("facade", "./public");
    let first = read_overlay(&mut edits, &mut cache, &files, &root).unwrap();
    let block = first.module.root.items.as_ptr();
    assert_eq!(first.source_map.get(FileId(0)), Some(root.as_str()));
    assert_eq!(edits.retained_overlay_files(), 2);
    assert_eq!(facade.reads.get(), 1);
    assert_eq!(private.reads.get(), 1);

    files.insert(dependency, &same);
    files.remove(Path::new(MAIN));
    files.remove(Path::new("C:/nepl-test/user/other.nepl"));
    let next = root.replace("11", "123456");
    let second = read_overlay(&mut edits, &mut cache, &files, &next).unwrap();
    assert_eq!(second.module.root.items.as_ptr(), block);
    assert_eq!(second.source_map.get(FileId(0)), Some(next.as_str()));
    assert_eq!(facade.reads.get(), 1);
    assert_eq!(same.reads.get(), 0);
    assert_eq!(other.reads.get(), 0);
    assert_eq!(entry.reads.get(), 0);
    assert_eq!(edits.hits(), 1);

    files.insert(dependency, &edited);
    let third = read_overlay(&mut edits, &mut cache, &files, &next).unwrap();
    assert!(third.source_map.iter_paths().any(|(id, path)| {
        Path::new(path.as_str()) == dependency && third.source_map.get(id) == Some(edited.text)
    }));
    assert_eq!(edited.reads.get(), 1);
    assert_eq!(facade.reads.get(), 2);
    assert_eq!(edits.stores(), 2);
    files.remove(dependency);
    assert!(read_overlay(&mut edits, &mut cache, &files, &next).is_err());
    assert_eq!(edits.hits(), 1);
    assert_eq!(edits.retained_files(), 0);
}

#[test]
fn an_overlay_of_a_bundled_path_bypasses_both_levels_of_reuse() {
    let mut edits = BundledEdits::default();
    let mut cache = session();
    let changed = CountedText::new("pub fn substitute %fn void i32 \\void:\n    42\n");
    let path = Path::new("C:/nepl-test/stdlib/facade.nepl");
    let files = BTreeMap::from([(path, &changed)]);
    let _ = read_overlay(&mut edits, &mut cache, &BTreeMap::new(), SIMPLE).unwrap();
    assert_eq!(edits.retained_files(), 4);
    let loaded = read_overlay(&mut edits, &mut cache, &files, SIMPLE).unwrap();
    assert_eq!(loaded.source_map.get(FileId(1)), Some(changed.text));
    assert_eq!(loaded.source_map.iter_paths().count(), 2);
    assert_eq!(edits.retained_files(), 0);
    let _ = read_overlay(&mut edits, &mut cache, &BTreeMap::new(), SIMPLE).unwrap();
    assert_eq!(edits.retained_files(), 4);
    assert_eq!(edits.hits(), 0);
    assert_eq!(edits.stores(), 2);
}

fn counted<T>(text: &str, f: impl FnOnce() -> T) -> (T, usize) {
    entry_source::WATCH.with(|watch| {
        watch.replace(Some((text.to_string(), 0)));
        let result = f();
        let (_, count) = watch.take().unwrap();
        (result, count)
    })
}

#[test]
fn the_entry_is_lexed_once_with_and_without_a_provider_cache() {
    let source = "#entry main\n#no_prelude\n// 日本語\nfn main %fn void str \\void:\n    \"東西\"\n";
    let path = PathBuf::from(MAIN);
    let (native, calls) = counted(source, || loader().load_inline(path.clone(), source.into()).unwrap());
    assert_eq!(calls, 1);
    let mut cache = session();
    for cached in [false, true, true] {
        let (loaded, calls) = counted(source, || {
            let mut provider = |_: &PathBuf| panic!("no imports");
            if cached {
                loader().load_inline_with_provider_and_cache(
                    path.clone(), source.into(), &mut provider, &mut cache,
                )
            } else {
                loader().load_inline_with_provider(path.clone(), source.into(), &mut provider)
            }
        });
        let loaded = loaded.unwrap();
        assert_eq!(calls, 1);
        assert_eq!(loaded.module, native.module);
        assert_eq!(loaded.module_surface, native.module_surface);
        assert_eq!(loaded.source_map.get(LOCAL_FILE), Some(source));
    }
}

#[test]
fn a_missed_output_lookup_transfers_tokens_only_for_the_current_entry() {
    let sources = bundle(false, false);
    let mut edits = BundledEdits::<String>::default();
    let mut cache = session();
    let first = SIMPLE.replace("11", "12 // 編集前");
    let next = SIMPLE.replace("11", "34 // 編集後");
    let changed = next.replace("facade", "extra");
    for text in [&first, &next, &changed] {
        let reference = crate::source_cache_key::compiled_source_cache_key_part(text);
        let (loaded, calls) = counted(text, || {
            let source = EntrySource::new(text);
            assert_eq!(source.compiled_cache_key(), reference);
            edits.load_entry_with_overlay(
                &mut loader(), &mut cache, sources, &BTreeMap::new(),
                PathBuf::from(MAIN), source, MODE, |path| LoaderError::Io(path_to_source_label(path)),
            ).unwrap()
        });
        assert_eq!(calls, 1);
        compare_fresh(&loaded, text, sources);
    }
    assert_eq!(edits.hits(), 1);
    assert_eq!(edits.stores(), 2);
}

#[test]
fn a_prepared_entry_retains_diagnostics_and_never_revives_an_old_revision() {
    let mut edits = BundledEdits::<String>::default();
    let mut cache = session();
    let sources = bundle(false, false);
    let path = PathBuf::from(MAIN);
    for text in [SIMPLE.replace("11", "\"語"), SIMPLE.replace("11", "let")] {
        let _ = read(&mut edits, &mut cache, sources, SIMPLE, MODE);
        let mut current = loader();
        let parsed = cache.stats().bundled_analysis.parsed;
        let (error, calls) = counted(&text, || {
            let source = EntrySource::new(&text);
            let _ = source.compiled_cache_key();
            edits.load_entry_with_overlay(
                &mut current, &mut cache, sources, &BTreeMap::new(), path.clone(),
                source, MODE, |path| LoaderError::Io(path_to_source_label(path)),
            ).unwrap_err()
        });
        let expected = loader().load_inline_with_provider(
            path.clone(), text.clone(),
            &mut |p| Ok(sources.get(p).expect("known dependency").to_string()),
        ).unwrap_err();
        assert_eq!(error.to_string(), expected.to_string());
        assert_eq!(current.bundled_analysis_stats().parsed, 1);
        assert_eq!(cache.stats().bundled_analysis.parsed, parsed + 1);
        assert_eq!(current.source_map().get(LOCAL_FILE), Some(text.as_str()));
        assert_eq!(edits.retained_files(), 0);
        assert_eq!(calls, 1);
    }
}

#[test]
fn changed_test_imports_and_dependency_text_have_independent_tokens() {
    let mut cache = session();
    let mut edits = BundledEdits::<String>::default();
    let path = Path::new("C:/nepl-test/user/helper.nepl");
    let original = SIMPLE.replace("facade", "./helper");
    let enabled = original.replace("as *", "as * with tests");
    let old = String::from("#no_prelude\n#test\npub fn check %fn void i32 \\void:\n    3\n");
    let new = old.replace("3", "52");
    for (text, dependency, active) in [
        (&original, &old, false), (&enabled, &old, true), (&enabled, &new, true),
    ] {
        let overlay = BTreeMap::from([(path, dependency)]);
        let (loaded, calls) = counted(text, || {
            let source = EntrySource::new(text);
            let _ = source.compiled_cache_key();
            edits.load_entry_with_overlay(
                &mut loader(), &mut cache, bundle(false, false), &overlay,
                PathBuf::from(MAIN), source, MODE, |p| LoaderError::Io(path_to_source_label(p)),
            ).unwrap()
        });
        assert_eq!(calls, 1);
        assert_eq!(loaded.source_map.get(FileId(1)), Some(dependency.as_str()));
        let has_test = loaded.module.root.items.iter().any(|item| {
            matches!(item, Stmt::Directive(Directive::Test { span }) if span.file_id == FileId(1))
        });
        assert_eq!(has_test, active);
        let fresh = loader().load_inline_with_provider(
            PathBuf::from(MAIN), text.clone(), &mut |p| {
                assert_eq!(p, path);
                Ok(dependency.clone())
            },
        ).unwrap();
        assert_eq!(loaded.module, fresh.module);
        assert_eq!(loaded.module_surface, fresh.module_surface);
    }
    assert_eq!(edits.hits(), 0);
    assert_eq!(edits.stores(), 3);
}

fn dependency_hash(
    current: &Loader,
    cache: &mut LoaderSessionCache,
    sources: &'static Sources,
    path: &str,
    text: &str,
) -> u64 {
    current.root_dependency_aggregate_public_surface_hash_for_source_with_cache(
        PathBuf::from(path), text,
        &mut |p| Ok(sources.get(p).expect("known dependency").to_string()), cache,
    ).unwrap()
}

#[test]
fn hashing_the_loaded_revision_reuses_only_its_root_outline() {
    let mut current = loader();
    let mut edits = BundledEdits::<String>::default();
    let mut cache = session();
    let sources = bundle(false, false);
    let next = SIMPLE.replace("11", "15 // 本文の変更");
    for text in [SIMPLE, &next] {
        let expected = dependency_hash(&loader(), &mut session(), sources, MAIN, text);
        let (hash, calls) = counted(text, || {
            let _ = edits.load(
                &mut current, &mut cache, sources, PathBuf::from(MAIN), text, MODE,
                |p| LoaderError::Io(path_to_source_label(p)),
            ).unwrap();
            dependency_hash(&current, &mut cache, sources, MAIN, text)
        });
        assert_eq!(hash, expected);
        assert_eq!(calls, 1);
    }
    assert_eq!(edits.hits(), 1);
    // 再公開先が変われば、ルートの字句列を使い回しても依存先の識別子が変わる。
    let previous = dependency_hash(&current, &mut session(), sources, MAIN, &next);
    let changed = bundle(false, true);
    let expected = dependency_hash(&loader(), &mut session(), changed, MAIN, &next);
    let (hash, calls) = counted(&next, || {
        dependency_hash(&current, &mut session(), changed, MAIN, &next)
    });
    assert_eq!(calls, 0);
    assert_eq!(hash, expected);
    assert_ne!(hash, previous);
}

#[test]
fn other_sources_and_failed_loads_do_not_inherit_the_last_outline() {
    let mut current = loader();
    let mut edits = BundledEdits::<String>::default();
    let sources = bundle(false, false);
    let mut cache = session();
    let _ = edits.load(
        &mut current, &mut cache, sources, PathBuf::from(MAIN), SIMPLE, MODE,
        |p| LoaderError::Io(path_to_source_label(p)),
    ).unwrap();
    let changed = SIMPLE.replace("facade", "extra");
    let check = |loader_under_test: &Loader, path: &str, text: &str| {
        let expected = dependency_hash(&loader(), &mut session(), sources, path, text);
        let (hash, calls) = counted(text, || {
            dependency_hash(loader_under_test, &mut session(), sources, path, text)
        });
        assert_eq!(hash, expected);
        assert_eq!(calls, 1);
    };
    check(&current, MAIN, &changed);
    check(&current, "C:/nepl-test/user/other.nepl", SIMPLE);
    let broken = SIMPLE.replace("11", "\"未完");
    assert!(edits.load(
        &mut current, &mut cache, sources, PathBuf::from(MAIN), &broken, MODE,
        |p| LoaderError::Io(path_to_source_label(p)),
    ).is_err());
    check(&current, MAIN, &broken);
    current.load_inline_with_provider(
        PathBuf::from(MAIN), SIMPLE.into(),
        &mut |p| Ok(sources.get(p).expect("known dependency").to_string()),
    ).unwrap();
    check(&current, MAIN, SIMPLE);
}

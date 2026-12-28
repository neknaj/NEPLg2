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

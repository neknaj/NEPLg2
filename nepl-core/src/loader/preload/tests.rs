use super::*;

fn preload(
    loader: &Loader,
    cache: &mut ShallowTypeArityHintCache,
    path: &PathBuf,
    text: String,
) {
    let mut source = Some(text);
    let mut provider = |requested: &PathBuf| {
        assert_eq!(requested, path);
        source.take().ok_or_else(|| LoaderError::Io(String::from("unexpected second read")))
    };
    loader.shallow_type_arity_hints_from_file_with(
        path, FileId(0), &mut BTreeSet::new(), cache, &mut provider,
        Some(&mut LoaderSessionCache::new_content_addressed_stdlib("snapshot")),
    ).unwrap();
    assert!(source.is_none());
}

#[test]
fn the_original_allocation_and_only_an_existing_hash_move_in_load_order() {
    let loader = Loader::new(PathBuf::from("C:/nepl-test/stdlib"));
    let bundled = loader.stdlib_root.join("bundled.nepl");
    let local = canonicalize_path(&PathBuf::from("C:/nepl-test/user/local.nepl"));
    let library = String::from("#no_prelude\npub struct Box<.T>:\n    item %.T\n");
    let program = String::from("#no_prelude\n// 本文\npub fn num %fn void i32 \\void:\n    1\n");
    let original = (library.as_ptr(), program.as_ptr());
    let expected_hash = fnv1a64(library.as_bytes());
    let mut cache = ShallowTypeArityHintCache::for_snapshot();
    preload(&loader, &mut cache, &bundled, library);
    preload(&loader, &mut cache, &local, program);

    let mut map = SourceMap::new();
    let mut missing = |path: &PathBuf| Err(LoaderError::Io(path_to_source_label(path)));
    let (id, source) = cache.register(&mut map, &local, &mut missing).unwrap();
    assert_eq!(id, FileId(0));
    assert_eq!(source.text.as_ptr(), original.1);
    assert_eq!(source.hash.get(), None);
    let (id, source) = cache.register(&mut map, &bundled, &mut missing).unwrap();
    assert_eq!(id, FileId(1));
    assert_eq!(source.text.as_ptr(), original.0);
    assert_eq!(source.hash.get(), Some(&expected_hash));
    assert!(cache.pending.as_ref().unwrap().files.iter().all(Option::is_none));
    assert!(cache.register(&mut map, &bundled, &mut missing).is_err());
}

#[test]
fn a_mutable_provider_and_a_snapshot_over_capacity_both_read_again() {
    let loader = Loader::new(PathBuf::from("C:/nepl-test/stdlib"));
    let path = loader.stdlib_root.join("item.nepl");
    let old = "#no_prelude\npub fn n %fn void i32 \\void:\n    1\n";
    let mut oversized = String::with_capacity(entry_edit::MAX_DEPENDENCY_BYTES + 1);
    oversized.push_str(old);
    for (mut cache, first, second) in [
        (ShallowTypeArityHintCache::new(), old.to_string(), old.replace("    1", "    2")),
        (ShallowTypeArityHintCache::for_snapshot(), oversized, old.to_string()),
    ] {
        preload(&loader, &mut cache, &path, first);
        let mut map = SourceMap::new();
        let mut reads = 0;
        let (_, source) = cache.register(&mut map, &path, &mut |_| {
            reads += 1;
            Ok(second.clone())
        }).unwrap();
        assert_eq!(reads, 1);
        assert_eq!(source.text, second.as_str());
        assert_eq!(source.hash.get(), None);
        assert_eq!(source.hash(), fnv1a64(second.as_bytes()));
    }
}

#[test]
fn file_and_capacity_limits_cover_one_traversal() {
    let mut pending = PendingSources::default();
    for _ in 0..entry_edit::MAX_FILES {
        let slot = pending.store(String::new(), OnceCell::new()).unwrap();
        assert!(pending.take(slot).is_some());
        assert!(pending.take(slot).is_none());
    }
    assert!(pending.store(String::new(), OnceCell::new()).is_none());

    let last = String::from("x");
    let mut pending = PendingSources {
        bytes: entry_edit::MAX_DEPENDENCY_BYTES - last.capacity(),
        ..Default::default()
    };
    let slot = pending.store(last, OnceCell::new()).unwrap();
    assert!(pending.take(slot).is_some());
    assert!(pending.store(String::from("x"), OnceCell::new()).is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn filesystem_declarations_and_tree_use_one_revision_per_load() {
    let dir = tempfile::tempdir().unwrap();
    let mut loader = Loader::new(dir.path().to_path_buf());
    let dependency = loader.stdlib_root.join("item.nepl");
    let original = "#no_prelude\npub struct Row<.T>:\n    item %.T\n";
    let changed = "#no_prelude\npub struct Column<.T>:\n    item %.T\n";
    fs::write(&dependency, original).unwrap();
    let mut cache = ShallowTypeArityHintCache::for_snapshot();
    let hints = loader
        .shallow_type_arity_hints_from_file(
            &dependency, LOCAL_FILE, &mut BTreeSet::new(), &mut cache,
        )
        .unwrap();
    assert!(hints.hints.contains(&(String::from("Row"), 1)));
    fs::write(&dependency, changed).unwrap();
    let mut map = SourceMap::new();
    let module = loader
        .load_file(
            dependency.clone(), &mut map, &mut BTreeMap::new(), &mut BTreeSet::new(),
            &mut BTreeSet::from([dependency]), &mut cache, false,
        )
        .unwrap();
    assert_eq!(map.get(LOCAL_FILE), Some(original));
    assert!(module.root.items.iter().any(|stmt| {
        matches!(stmt, Stmt::StructDef(def) if def.name.name == "Row")
    }));

    let loaded = loader.load_inline(
        dir.path().join("main.nepl"), String::from("#no_prelude\n#import \"item\" as *\n"),
    ).unwrap();
    assert_eq!(loaded.source_map.get(FileId(1)), Some(changed));
    assert!(loaded.module.root.items.iter().any(|stmt| {
        matches!(stmt, Stmt::StructDef(def) if def.name.name == "Column")
    }));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn bundled_filesystem_load_keeps_aliases_and_only_restores_reachable_modules() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("parts")).unwrap();
    let sources = BTreeMap::from([
        (String::from("item.nepl"), String::from("#no_prelude\npub fn n %fn void i32 \\void:\n    1\n")),
        (String::from("facade.nepl"), String::from("#no_prelude\npub #import \"item\" as *\n")),
        (String::from("unused.nepl"), String::from("#no_prelude\npub fn spare %fn void i32 \\void:\n    0\n")),
    ]);
    for (name, source) in &sources {
        fs::write(root.join(name), source).unwrap();
    }
    let entry = root.join("main.nepl");
    fs::write(&entry, "#no_prelude\n#import \"facade\" as *\n#import \"./parts/../item\" as *\n").unwrap();
    let expected = Loader::new(root.to_path_buf()).load(&entry).unwrap();
    let data = BundledAnalysis::build(root, &sources).unwrap();
    let mut loader = Loader::new(root.to_path_buf()).with_bundled_analysis(data.leak());
    let actual = loader.load(&entry).unwrap();
    assert_eq!(actual.module, expected.module);
    assert_eq!(actual.module_surface, expected.module_surface);
    assert_eq!(actual.source_map.iter_paths().count(), 3);
    for (file, spec) in [(FileId(0), "./parts/../item"), (FileId(1), "item")] {
        assert_eq!(actual.source_map.resolved_import(file, spec), Some(&[FileId(2)][..]));
    }
    assert_eq!(
        loader.bundled_analysis_stats(),
        BundledAnalysisStats { outlines: 2, modules: 2, parsed: 1 },
    );
    let changed = sources["item.nepl"].replace("    1", "    2");
    fs::write(root.join("item.nepl"), &changed).unwrap();
    let next = loader.load(&entry).unwrap();
    assert_eq!(next.source_map.get(FileId(2)), Some(changed.as_str()));
    assert_eq!(next.module, Loader::new(root.to_path_buf()).load(&entry).unwrap().module);
    assert_eq!(loader.bundled_analysis_stats().modules, 3);
}

#[cfg(unix)]
#[test]
fn resolving_a_parent_after_a_link_keeps_the_link_target() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("real/child")).unwrap();
    std::os::unix::fs::symlink(root.join("real/child"), root.join("alias")).unwrap();
    fs::write(root.join("item.nepl"), "").unwrap();
    fs::write(root.join("real/item.nepl"), "").unwrap();
    let loader = Loader::new(root.to_path_buf());
    let base = loader.stdlib_root.join("main.nepl");
    let mut cache = ShallowTypeArityHintCache::for_snapshot();
    for _ in 0..2 {
        assert_eq!(cache.resolve_import(&loader, &base, "./item"), loader.stdlib_root.join("item.nepl"));
        assert_eq!(cache.resolve_import(&loader, &base, "./alias/../item"), loader.stdlib_root.join("real/item.nepl"));
    }
    assert_eq!(cache.resolved_imports.len(), 2);
}

#[test]
fn loaded_dependency_snapshots_include_the_resolved_sources_but_not_entry_literals() {
    let mut loader = Loader::new(PathBuf::from("C:/nepl-test/stdlib"));
    let path = loader.stdlib_root.join("item.nepl");
    let entry = PathBuf::from("C:/nepl-test/user/program.nepl");
    let item = core::cell::Cell::new("#no_prelude\npub fn get %fn void i32 \\void: 40\n");
    let mut provider = |requested: &PathBuf| {
        assert_eq!(requested, &path);
        Ok(item.get().to_string())
    };
    let mut load = |loader: &mut Loader, number| {
        let source =
            format!("#no_prelude\n#import \"item\" as *\nfn main %fn void i32 \\void: {number}\n");
        loader
            .load_inline_with_provider(entry.clone(), source, &mut provider)
            .unwrap();
    };
    load(&mut loader, 1);
    let first = loader.loaded_dependency_snapshot_hash();
    load(&mut loader, 2);
    assert_eq!(first, loader.loaded_dependency_snapshot_hash());
    item.set("#no_prelude\npub fn get %fn void i32 \\void: 41\n");
    assert_eq!(first, loader.loaded_dependency_snapshot_hash());
    load(&mut loader, 2);
    assert_ne!(first, loader.loaded_dependency_snapshot_hash());
}

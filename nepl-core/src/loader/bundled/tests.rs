use super::*;
use alloc::vec;

fn files() -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            "records.nepl".into(),
            "#no_prelude\npub struct Row<.T>:\n    item %.T\n".into(),
        ),
        (
            "query.nepl".into(),
            "#no_prelude\n#import \"records\" as *\npub fn read %fn Row i32 i32 \\value: value.item\n".into(),
        ),
    ])
}

fn build(files: &BTreeMap<String, String>) -> Vec<u8> {
    BundledAnalysis::build(Path::new("C:/stdlib-build"), files).unwrap()
}

#[test]
fn paths_are_relative_and_the_restored_tree_uses_the_current_file_id() {
    let sources = files();
    let data = build(&sources);
    let other = BundledAnalysis::build(Path::new("C:/other/stdlib"), &sources).unwrap();
    assert_eq!(data, other);
    let bundle = BundledAnalysis::open(&data).unwrap();
    assert_eq!(bundle.module_count(), 2);
    let source = &sources["query.nepl"];
    let record = bundle.lookup(Path::new("query.nepl"), source).unwrap();
    let loader = Loader::new(PathBuf::from("C:/different"));
    for id in [FileId(1), FileId(47)] {
        let hints = vec![(String::from("Row"), 1)];
        let original = loader
            .parse_module_with_type_arity_hints(id, source.clone(), hints.clone())
            .unwrap();
        let restored = record.restore(id, source, &hints).unwrap();
        assert_eq!(restored, original);
        let extra = vec![("Ignored".into(), 2), ("Row".into(), 1)];
        assert_eq!(record.restore(id, source, &extra), Some(original));
        assert!(record.restore(id, source, &[("Row".into(), 2)]).is_none());
        assert!(record.restore(id, source, &[]).is_none());
    }
}

#[test]
fn restored_lambda_bindings_match_fresh_parsing_after_file_remapping() {
    let source = r#"#no_prelude
pub fn run %fn void i32 \void:
    let first apply 0 \x:
        1
    apply first \x:
        x
fn apply %fn i32 fn fn i32 i32 i32 \arg\f:
    f arg
"#;
    let data = build(&BTreeMap::from([("callbacks.nepl".into(), source.into())]));
    let bundle = BundledAnalysis::open(&data).unwrap();
    let record = bundle.lookup(Path::new("callbacks.nepl"), source).unwrap();
    let loader = Loader::new(PathBuf::from("C:/different"));
    for id in [FileId(0), FileId(7), FileId(105)] {
        let expected = loader
            .parse_module_with_type_arity_hints(id, source, vec![])
            .unwrap();
        assert_eq!(record.restore(id, source, &[]), Some(expected));
    }
}

#[test]
fn outline_and_tree_share_validation_only_for_the_same_bundled_record() {
    let sources = files();
    let data = build(&sources);
    let mut broken = data.clone();
    *broken.last_mut().unwrap() ^= 1;
    let loader = Loader::new("C:/workspace/stdlib".into()).with_bundled_analysis(data.leak());
    let path = loader.stdlib_root.join("records.nepl");
    let text = &sources["records.nepl"];
    let source = LoaderSource::new(text);
    let scans = |loader: &Loader| loader.bundled.as_ref().unwrap().checksum_scans.get();
    assert!(loader.bundled_outline(&path, &source).is_some());
    assert_eq!(scans(&loader), 1);
    for id in [FileId(2), FileId(17)] {
        let expected = loader.parse_module_with_type_arity_hints(id, text, vec![]).unwrap();
        let observed = LoaderSource::new(text);
        assert_eq!(loader.bundled_module(&path, id, &observed, &[]), Some(expected));
    }
    let changed = text.replace("item", "field");
    let edited = LoaderSource::new(&changed);
    assert!(loader.bundled_outline(&path, &edited).is_none());
    assert!(loader.bundled_module(&path, FileId(2), &edited, &[]).is_none());
    assert_eq!(scans(&loader), 1);

    let query = loader.stdlib_root.join("query.nepl");
    let input = LoaderSource::new(&sources["query.nepl"]);
    assert!(loader.bundled_outline(&query, &input).is_some());
    assert!(loader.bundled_module(&query, FileId(3), &input, &[]).is_none());
    assert!(loader.bundled_module(&query, FileId(3), &input, &[("Row".into(), 1)]).is_some());
    assert_eq!(scans(&loader), 2);

    let loader = loader.with_bundled_analysis(broken.leak());
    assert_eq!(scans(&loader), 0);
    assert!(loader.bundled_outline(&path, &source).is_none());
    assert!(loader.bundled_module(&path, FileId(3), &source, &[]).is_none());
    assert!(loader.bundled.as_ref().unwrap().checked.borrow().is_empty());
    assert_eq!(scans(&loader), 2);
    assert!(loader.bundled_outline(&query, &input).is_some());
    assert_eq!(scans(&loader), 3);
}

#[test]
fn corrupt_records_and_changed_sources_fall_back_to_parsing() {
    let sources = files();
    let data = build(&sources);
    let name = Path::new("records.nepl");
    let source = &sources["records.nepl"];
    let lookup = |data: &[u8]| {
        BundledAnalysis::open(data)
            .and_then(|bundle| bundle.lookup(name, source))
            .is_some()
    };
    assert!(lookup(&data));
    let mut old_schema = data.clone();
    old_schema[..MAGIC.len()].copy_from_slice(b"NEPLSTD1");
    assert!(BundledAnalysis::open(&old_schema).is_none());
    for end in 0..data.len() {
        assert!(!lookup(&data[..end]));
    }
    let mut broken = data.clone();
    for byte in [0, 8, HEADER + INDEX_ENTRY + 12, data.len() - 1] {
        broken[byte] ^= 128;
        assert!(!lookup(&broken));
        broken[byte] ^= 128;
    }
    let bundle = BundledAnalysis::open(&data).unwrap();
    assert!(bundle.lookup(name, &source.replace("Row", "Tag")).is_none());
    assert!(bundle.lookup(Path::new("copy.nepl"), source).is_none());
    // 最後のレコードだけが破損した場合は、先頭の query を引き続き復元できる。
    *broken.last_mut().unwrap() ^= 128;
    for (bytes, counts) in [(old_schema, (0, 3)), (broken, (1, 2))] {
        let mut cache = LoaderSessionCache::new("analysis-test");
        let stats = assert_query_matches_source(&sources, bytes.leak(), &mut cache, 1);
        assert_eq!((stats.modules, stats.parsed), counts);
    }
    let loader = Loader::new("C:/workspace/stdlib".into()).with_bundled_analysis(data.leak());
    let canon = loader.stdlib_root.join(name);
    let edited = source.replace("item", "field");
    let actual = loader
        .parse_source(&canon, FileId(8), &LoaderSource::new(&edited), vec![])
        .unwrap();
    let expected = loader
        .parse_module_with_type_arity_hints(FileId(8), edited, vec![])
        .unwrap();
    assert_eq!(actual, expected);
    assert_eq!(loader.bundled_analysis_stats().parsed, 1);
}

fn assert_query_matches_source(
    sources: &BTreeMap<String, String>,
    data: &'static [u8],
    cache: &mut LoaderSessionCache,
    number: u32,
) -> BundledAnalysisStats {
    let root = PathBuf::from("C:/workspace/stdlib");
    let entry = PathBuf::from("C:/workspace/query.nepl");
    let mut loader = Loader::new(root.clone()).with_bundled_analysis(data);
    let base = loader.stdlib_root.clone();
    let mut provider = |path: &PathBuf| {
        let local = path
            .strip_prefix(&base)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        sources
            .get(&local)
            .cloned()
            .ok_or_else(|| LoaderError::Io(local))
    };
    let main = format!("#no_prelude\n#import \"query\" as *\nfn main %fn void i32 \\void: {number}\n");
    let plain = Loader::new(root)
        .load_inline_with_provider(entry.clone(), main.clone(), &mut provider)
        .unwrap();
    let restored = loader
        .load_inline_with_provider_and_cache(entry, main, &mut provider, cache)
        .unwrap();
    assert_eq!(plain.module, restored.module);
    let stats = loader.bundled_analysis_stats();
    if stats.modules == 2 {
        assert_eq!(loader.bundled.as_ref().unwrap().checksum_scans.get(), 2);
    }
    stats
}

#[test]
fn a_user_file_is_always_parsed_and_warm_imports_come_from_the_session() {
    let sources = files();
    let data = build(&sources).leak();
    let mut cache = LoaderSessionCache::new("analysis-test");
    for number in [1, 2] {
        assert_query_matches_source(&sources, data, &mut cache, number);
        let stats = cache.stats().bundled_analysis;
        assert_eq!(stats.modules, 2);
        assert_eq!(stats.parsed, number);
        assert!(stats.outlines >= 2);
    }
    assert!(cache.stats().parsed_module_hits >= 2);
    cache.set_bundled_analysis_enabled(false);
    assert_eq!(cache.stats(), LoaderSessionCacheStats::default());
    assert!(!cache.bundled_analysis_enabled());
}

#[test]
fn changing_imported_arity_reparses_the_unchanged_dependent_in_a_warm_session() {
    let mut sources = BTreeMap::from([
        (
            "records.nepl".into(),
            "#no_prelude\npub struct Cell:\n    value %i32\npub struct Row<.T>:\n    tag %.T\n    item %i32\n".into(),
        ),
        (
            "query.nepl".into(),
            "#no_prelude\n#import \"records\" as *\npub fn read %fn Row Cell i32 \\value: value.item\n".into(),
        ),
    ]);
    let data = build(&sources).leak();
    let mut cache = LoaderSessionCache::new("analysis-test");
    let first = assert_query_matches_source(&sources, data, &mut cache, 1);
    assert_eq!((first.modules, first.parsed), (2, 1));

    // 同じ前置型の列で、Cell は引数型の一部から戻り値の型に移る。
    sources.insert(
        "records.nepl".into(),
        "#no_prelude\npub struct Cell<.T>:\n    value %.T\npub struct Row:\n    item %Cell i32\n".into(),
    );
    let edited = assert_query_matches_source(&sources, data, &mut cache, 1);
    assert_eq!((edited.modules, edited.parsed), (0, 3));
}

#[test]
fn an_invalid_parse_is_never_restored_as_a_success() {
    let mut sources = files();
    sources.insert(
        "invalid.nepl".into(),
        "#no_prelude\npub fn bad %fn\n".into(),
    );
    let data = build(&sources);
    let bundle = BundledAnalysis::open(&data).unwrap();
    let source = &sources["invalid.nepl"];
    if let Some(record) = bundle.lookup(Path::new("invalid.nepl"), source) {
        assert!(record.restore(FileId(12), source, &[]).is_none());
    }
}

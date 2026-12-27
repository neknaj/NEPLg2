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
    let loader = Loader::new("C:/workspace/stdlib".into()).with_bundled_analysis(broken.leak());
    let canon = loader.stdlib_root.join(name);
    let edited = source.replace("item", "field");
    let actual = loader
        .parse_source(&canon, FileId(8), edited.clone(), vec![])
        .unwrap();
    let expected = loader
        .parse_module_with_type_arity_hints(FileId(8), edited, vec![])
        .unwrap();
    assert_eq!(actual, expected);
    assert_eq!(loader.bundled_analysis_stats().parsed, 1);
}

#[test]
fn a_user_file_is_always_parsed_and_warm_imports_come_from_the_session() {
    let sources = files();
    let data = build(&sources).leak();
    let root = PathBuf::from("C:/workspace/stdlib");
    let entry = PathBuf::from("C:/workspace/query.nepl");
    let mut cache = LoaderSessionCache::new("analysis-test");
    for number in [1, 2] {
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
        let main =
            format!("#no_prelude\n#import \"query\" as *\nfn main %fn void i32 \\void: {number}\n");
        let plain = Loader::new(root.clone())
            .load_inline_with_provider(entry.clone(), main.clone(), &mut provider)
            .unwrap();
        let restored = loader
            .load_inline_with_provider_and_cache(entry.clone(), main, &mut provider, &mut cache)
            .unwrap();
        assert_eq!(plain.module, restored.module);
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

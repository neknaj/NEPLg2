//! 配布対象全件の初回解析を計測し、生成したバイナリをソースと照合する。
//! 集計単位はナノ秒である。照合用の再解析と等値比較は、生成時間と復元時間から除外する。

use super::*;
use std::fmt::Write;
use std::time::{Duration, Instant};

#[path = "../../../../../scripts/stdlib_sources.rs"]
mod input;

#[derive(Default)]
pub(super) struct Build {
    pub(super) lex_outline: Duration,
    pub(super) outline: Duration,
    pub(super) resolve: Duration,
    pub(super) hints: Duration,
    pub(super) lex_module: Duration,
    pub(super) parse: Duration,
    pub(super) encode_outline: Duration,
    pub(super) encode_module: Duration,
    pub(super) compress: Duration,
    pub(super) surfaces: ShallowTypeArityHintCache,
}

#[derive(Default)]
struct Verification {
    lookup: Duration,
    decode_outline: Duration,
    resolve: Duration,
    hints: Duration,
    restore: Duration,
    reference: Duration,
    lex_errors: usize,
    missing_hints: usize,
    parse_errors: usize,
    verified: usize,
    outline_bytes: usize,
    module_bytes: usize,
    compressed_bytes: usize,
}

pub(super) fn timed<T>(duration: &mut Duration, work: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let value = work();
    *duration += start.elapsed();
    value
}

fn verify(
    root: &Path,
    sources: &BTreeMap<String, String>,
    bytes: &[u8],
    mut cache: ShallowTypeArityHintCache,
) -> Verification {
    let loader = Loader::new(root.to_path_buf());
    let mut v = Verification::default();
    let bundle = timed(&mut v.lookup, || BundledAnalysis::open(bytes)).unwrap();
    assert_eq!(bundle.module_count(), cache.len());
    let mut records = Vec::with_capacity(cache.len());
    for (i, (name, src)) in sources.iter().enumerate() {
        let file = FileId(u32::try_from(i + 1).unwrap());
        let canon = loader.stdlib_root.join(name);
        let record = timed(&mut v.lookup, || bundle.lookup(Path::new(name), src));
        let Some(original) = cache.get_mut(&canon) else {
            assert!(record.is_none(), "{name}");
            assert!(
                lexer::lex(file, src)
                    .diagnostics
                    .iter()
                    .any(|d| d.severity == Severity::Error),
                "missing valid source: {name}"
            );
            v.lex_errors += 1;
            continue;
        };
        let record = record.unwrap_or_else(|| panic!("missing record: {name}"));
        let (outline, tail) = timed(&mut v.decode_outline, || {
            postcard::take_from_bytes::<SourceOutline>(record.outline)
        })
        .unwrap();
        assert!(tail.is_empty(), "{name}");
        let outline = timed(&mut v.resolve, || outline.resolve(&loader, &canon));
        let expected = &original.surface;
        assert_eq!(
            outline.local_type_arity_hints, expected.local_type_arity_hints,
            "{name}"
        );
        assert_eq!(outline.edges, expected.edges, "{name}");
        assert_eq!(outline.no_prelude, expected.no_prelude, "{name}");
        assert_eq!(
            outline.default_prelude_path, expected.default_prelude_path,
            "{name}"
        );
        assert_eq!(
            outline.implicit_default_prelude, expected.implicit_default_prelude,
            "{name}"
        );
        v.outline_bytes += record.outline.len();
        v.module_bytes += record.module_len;
        v.compressed_bytes += record.module.len();
        original.surface = outline.into();
        original.complete_hints = None;
        original.merged_declarations = None;
        records.push((file, canon, name, src, record));
    }

    // すべての宣言一覧を復元してから、依存先の型引数の個数を再計算する。
    for (file, canon, name, src, record) in records {
        let hints = timed(&mut v.hints, || {
            loader.imported_type_arity_hints_with(
                &canon,
                file,
                src,
                &mut cache,
                false,
                &mut |p| Err(LoaderError::Io(format!("external dependency: {p:?}"))),
                None,
            )
        });
        let Ok(hints) = hints else {
            assert_eq!(record.module_len, 0, "{name}");
            v.missing_hints += 1;
            continue;
        };
        let actual = timed(&mut v.restore, || record.restore(file, src, &hints));
        let source = src.clone();
        let expected = timed(&mut v.reference, || {
            loader.parse_module_with_type_arity_hints(file, source, hints)
        });
        match expected {
            Ok(module) => {
                assert!(actual.as_ref() == Some(&module), "module mismatch: {name}");
                v.verified += 1;
            }
            Err(_) => {
                assert_eq!(record.module_len, 0, "{name}");
                assert!(actual.is_none(), "{name}");
                v.parse_errors += 1;
            }
        }
    }
    assert!(v.verified > 0);
    assert_eq!(
        v.verified + v.lex_errors + v.missing_hints + v.parse_errors,
        sources.len()
    );
    v
}

fn measure() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../stdlib");
    let mut list = Duration::ZERO;
    let mut read = Duration::ZERO;
    let mut build = Duration::ZERO;
    let mut b = Build::default();
    let files = timed(&mut list, || input::sources(&root));
    let sources = timed(&mut read, || input::read_sources(&root, &files));
    assert_eq!(sources.len(), files.len());
    let bytes = timed(&mut build, || {
        BundledAnalysis::build_index(&root, &sources, Some(&mut b)).unwrap()
    });
    let v = verify(&root, &sources, &bytes, b.surfaces);

    let mut hash = FNV_OFFSET_BASIS;
    let mut source_bytes = 0;
    for (name, src) in &sources {
        fnv1a64_update(&mut hash, name.as_bytes());
        fnv1a64_update(&mut hash, &[0]);
        fnv1a64_update(&mut hash, src.as_bytes());
        fnv1a64_update(&mut hash, &[0xff]);
        source_bytes += src.len();
    }
    let lex_parse = b.lex_outline + b.lex_module + b.parse;
    let analysis = lex_parse + b.outline + b.resolve + b.hints;
    let serialization = b.encode_outline + b.encode_module;
    let restore = v.lookup + v.decode_outline + v.resolve + v.hints + v.restore;
    let mut json = format!(
        "{{\"case\":\"stdlib_full\",\"os\":\"{}\",\"arch\":\"{}\",\"debug_assertions\":{},\"source_fnv1a64\":\"{hash:016x}\",\"bundle_fnv1a64\":\"{:016x}\"",
        std::env::consts::OS,
        std::env::consts::ARCH,
        cfg!(debug_assertions),
        fnv1a64(&bytes),
    );
    for (key, n) in [
        ("files", files.len()),
        ("lex_errors", v.lex_errors),
        ("missing_hints", v.missing_hints),
        ("parse_errors", v.parse_errors),
        ("verified_modules", v.verified),
        ("source_bytes", source_bytes),
        ("outline_bytes", v.outline_bytes),
        ("module_bytes", v.module_bytes),
        ("compressed_module_bytes", v.compressed_bytes),
        ("bundle_bytes", bytes.len()),
    ] {
        write!(json, ",\"{key}\":{n}").unwrap();
    }
    for (key, duration) in [
        ("list", list),
        ("read", read),
        ("build", build),
        ("analysis", analysis),
        ("lex_parse", lex_parse),
        ("lex_outline", b.lex_outline),
        ("outline", b.outline),
        ("resolve", b.resolve),
        ("hints", b.hints),
        ("lex_module", b.lex_module),
        ("parse_with_trace", b.parse),
        ("serialize", serialization),
        ("serialize_outline", b.encode_outline),
        ("serialize_module", b.encode_module),
        ("compress", b.compress),
        ("restore", restore),
        ("lookup", v.lookup),
        ("decode_outline", v.decode_outline),
        ("restore_resolve", v.resolve),
        ("restore_hints", v.hints),
        ("restore_module", v.restore),
        ("verification_lex_parse", v.reference),
    ] {
        write!(json, ",\"{key}_ns\":{}", duration.as_nanos()).unwrap();
    }
    json.push('}');
    std::println!("\n{json}");
}

#[test]
#[ignore = "標準ライブラリ全件の初回解析を単独で計測する"]
fn full_stdlib_analysis() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(measure)
        .unwrap()
        .join()
        .unwrap();
}

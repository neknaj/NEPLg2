//! 配布する標準ライブラリを独立に検査する。利用者のソースや実行例は使用しない。

use nepl_core::diagnostic::{render_diagnostic, DiagnosticStyle};
use nepl_core::error::CoreError;
use nepl_core::loader::{Loader, LoaderError, LoaderSessionCache};
use nepl_core::resource::ResourceSummaryValueCache;
use nepl_core::source_map::SourceMap;
use nepl_core::BuildProfile;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};

fn report(unit: &str, error: &CoreError, sources: &SourceMap) {
    if let CoreError::Diagnostics(diagnostics) = error {
        for diagnostic in diagnostics {
            for line in render_diagnostic(diagnostic, sources, DiagnosticStyle::Plain).lines() {
                println!("cargo:warning=[{unit}] {line}");
            }
        }
        if !diagnostics.is_empty() {
            return;
        }
    }
    for line in error.to_string().lines() {
        println!("cargo:warning=[{unit}] {line}");
    }
}

#[derive(Default)]
pub(super) struct Checks {
    pub(super) debug: Vec<u8>,
    pub(super) release: Vec<u8>,
}

pub(super) fn build(sources: &BTreeMap<String, String>, hash: u64) -> Checks {
    let mut provider = |path: &PathBuf| {
        path.strip_prefix("/stdlib").ok()
            .and_then(Path::to_str)
            .and_then(|relative| sources.get(&relative.replace('\\', "/")))
            .cloned()
            .ok_or_else(|| LoaderError::Io(path.display().to_string()))
    };
    // 共通の依存先はソースと構文解析を共有し、型検査と初期化検査は単位ごとに行う。
    // 標準入力や端末制御の検査結果にかかわらず、標準出力を独立に検証する。
    let mut parsed = LoaderSessionCache::new(format!("stdlib:{hash:016x}"));
    let mut units = Vec::new();
    for unit in ["std/stdio", "std/stdio/print", "core/math/i32", "core/math/bool"] {
        let mut loader = Loader::new(PathBuf::from("/stdlib"));
        let source = format!("#target std\n#import \"{unit}\" as *\n");
        let loaded = match loader.load_inline_with_provider_and_cache(
            PathBuf::from("/library.nepl"), source, &mut provider, &mut parsed,
        ) {
            Ok(loaded) => loaded,
            Err(LoaderError::Core(error)) => {
                report(unit, &error, loader.source_map());
                continue;
            }
            Err(LoaderError::Io(message)) => {
                report(unit, &CoreError::Io(message), loader.source_map());
                continue;
            }
        };
        units.push((unit, loaded));
    }
    let check = |profile: BuildProfile| {
        let result = ResourceSummaryValueCache::build_bundled_initialized_check_units_with_profile(
            units.iter().map(|(name, loaded)| (*name, &loaded.module, &loaded.source_map)),
            hash,
            profile,
            |unit, error, map| report(&format!("{profile:?} {unit}"), error, map),
        );
        match result {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                println!("cargo:warning=[{profile:?}] No eligible initialized checks. The compiler will check every function.");
                Vec::new()
            }
            Err(error) => {
                println!("cargo:warning=[{profile:?}] Could not combine bundled initialized checks: {error}");
                Vec::new()
            }
        }
    };
    Checks {
        debug: check(BuildProfile::Debug),
        release: check(BuildProfile::Release),
    }
}

/// CLI の照合表は検査済みの単位に含まれる依存先だけを収録する。
/// 解析と同じ本文を連結し、各ファイルの UTF-8 バイト範囲をパス順に格納する。
pub(super) fn emit_provider(
    path: &Path,
    checks: &Checks,
    hash: u64,
    sources: &BTreeMap<String, String>,
) {
    let mut paths = BTreeSet::new();
    for bytes in [&checks.debug, &checks.release] {
        if !bytes.is_empty() {
            paths.extend(
                ResourceSummaryValueCache::bundled_initialized_check_paths(bytes)
                    .expect("could not read the file index of the generated library checks"),
            );
        }
    }
    let hash = (!paths.is_empty()).then_some(hash);
    let mut text = String::new();
    let mut code = format!(
        r#"pub const STDLIB_CHECKS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/stdlib.checks"));
pub const STDLIB_DEBUG_CHECKS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/stdlib.debug.checks"));
pub const STDLIB_CONTENT_HASH: Option<u64> = {hash:?};

const FILES: &[(&str, usize, usize)] = &[
"#
    );
    for name in paths {
        let relative = name.strip_prefix("/stdlib/").unwrap();
        let start = text.len();
        text.push_str(&sources[relative]);
        writeln!(code, "    ({name:?}, {start}, {}),", text.len()).unwrap();
    }
    code.push_str(r#"];

pub fn bundled_check_source(path: &str) -> Option<&'static str> {
    let index = FILES.binary_search_by(|entry| entry.0.cmp(path)).ok()?;
    let (_, start, end) = FILES[index];
    include_str!(concat!(env!("OUT_DIR"), "/stdlib.check_sources")).get(start..end)
}
"#);
    std::fs::write(path.with_file_name("stdlib.check_sources"), text).unwrap();
    std::fs::write(path, code).unwrap();
}

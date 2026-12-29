//! 配布するソースと同じファイル集合から、処理系に同梱する解析結果を生成する。

use nepl_core::loader::BundledAnalysis;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "stdlib_sources.rs"]
mod input;
pub use input::*;
#[path = "stdlib_checks.rs"]
mod checks;

/// Web 版は配布済みのソースを照合に使う。CLI では検査に必要な本文だけを出力する。
pub fn emit(root: &Path, files: &mut [PathBuf], out_dir: &Path, provider: Option<&Path>) -> String {
    println!("cargo:rerun-if-changed={}", root.display());
    println!("cargo:rerun-if-changed=../scripts/stdlib_analysis.rs");
    println!("cargo:rerun-if-changed=../scripts/stdlib_sources.rs");
    println!("cargo:rerun-if-changed=../scripts/stdlib_checks.rs");
    println!("cargo:rerun-if-env-changed=NEPL_NO_BUNDLED_STDLIB_ANALYSIS");
    sort_paths(files);
    let sources = read_sources(root, files);
    let hash = hash_stdlib_files(root, files, &sources);
    let (analysis, checked) = if std::env::var_os("NEPL_NO_BUNDLED_STDLIB_ANALYSIS").is_some() {
        (Vec::new(), checks::Checks::default())
    } else {
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(32 * 1024 * 1024)
                .spawn_scoped(scope, || {
                    let analysis = BundledAnalysis::build(root, &sources).unwrap();
                    let checked = checks::build(&sources, hash);
                    (analysis, checked)
                })
                .unwrap()
                .join()
                .unwrap()
        })
    };
    fs::write(out_dir.join("stdlib.analysis"), analysis).unwrap();
    fs::write(out_dir.join("stdlib.checks"), &checked.release).unwrap();
    fs::write(out_dir.join("stdlib.debug.checks"), &checked.debug).unwrap();
    if let Some(path) = provider {
        checks::emit_provider(path, &checked, hash, &sources);
    }
    format!("fnv1a64:{hash:016x}")
}

pub fn sort_paths(paths: &mut [PathBuf]) {
    paths.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
}

fn hash_stdlib_files(root: &Path, files: &[PathBuf], sources: &BTreeMap<String, String>) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for path in files {
        let rel = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
        fnv1a_update(&mut hash, rel.as_bytes());
        fnv1a_update(&mut hash, &[0]);
        fnv1a_update(&mut hash, sources[&rel].as_bytes());
        fnv1a_update(&mut hash, &[0xff]);
    }
    hash
}

const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}

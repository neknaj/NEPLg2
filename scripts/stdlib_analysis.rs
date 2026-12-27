//! 配布するソースと同じファイル集合から、処理系に同梱する解析結果を生成する。

use nepl_core::loader::BundledAnalysis;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn sources(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_nepl_files(root, &mut files);
    let tests = root.join("tests");
    let backup = root.join("tests_backup");
    files.retain(|p| !p.starts_with(&tests) && !p.starts_with(&backup));
    files.sort();
    files
}

pub fn collect_nepl_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_nepl_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("nepl") {
            out.push(path);
        }
    }
}

pub fn emit(root: &Path, files: &[PathBuf], out_dir: &Path) {
    println!("cargo:rerun-if-changed={}", root.display());
    println!("cargo:rerun-if-env-changed=NEPL_NO_BUNDLED_STDLIB_ANALYSIS");
    let output = out_dir.join("stdlib.analysis");
    if std::env::var_os("NEPL_NO_BUNDLED_STDLIB_ANALYSIS").is_some() {
        fs::write(output, []).unwrap();
        return;
    }

    let sources = files
        .iter()
        .map(|path| {
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            (name, fs::read_to_string(path).unwrap())
        })
        .collect::<BTreeMap<_, _>>();
    let root = root.to_path_buf();
    let bytes = std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || BundledAnalysis::build(&root, &sources))
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    fs::write(output, bytes).unwrap();
}

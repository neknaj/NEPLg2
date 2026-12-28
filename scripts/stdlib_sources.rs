//! 標準ライブラリの配布と全件計測で、対象と相対パスの表現を一致させる。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::string::String;
use std::vec::Vec;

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

pub fn read_sources(root: &Path, files: &[PathBuf]) -> BTreeMap<String, String> {
    files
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
        .collect()
}

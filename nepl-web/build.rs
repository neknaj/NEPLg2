use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "../scripts/compiler_commit.rs"]
mod compiler_commit;
#[path = "../scripts/stdlib_analysis.rs"]
mod stdlib_analysis;
use stdlib_analysis::collect_nepl_files;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    compiler_commit::emit();

    let stdlib_root = manifest_dir.join("../stdlib");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dest = out_dir.join("stdlib_entries.rs");

    let tests_root = stdlib_root.join("tests");
    let examples_root = manifest_dir.join("../examples");

    let mut std_files = stdlib_analysis::sources(&stdlib_root);
    sort_paths(&mut std_files);
    stdlib_analysis::emit(&stdlib_root, &std_files, &out_dir);

    let mut test_files = Vec::new();
    if tests_root.exists() {
        collect_nepl_files(&tests_root, &mut test_files);
    }
    sort_paths(&mut test_files);

    let mut example_files = Vec::new();
    if examples_root.exists() {
        collect_nepl_files(&examples_root, &mut example_files);
    }
    sort_paths(&mut example_files);

    let readme_path = manifest_dir.join("../README.md");

    let stdlib_hash = hash_stdlib_files(&stdlib_root, &std_files);

    let mut out = String::new();
    out.push_str(&format!("pub static STD_LIB_HASH: &str = \"{}\";\n", stdlib_hash));
    out.push_str("pub static STD_LIB_ENTRIES: &[(&str, &str)] = &[\n");
    for path in &std_files {
        let rel = path.strip_prefix(&stdlib_root).unwrap();
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let abs = path.display();
        out.push_str(&format!(
            "    (\"{}\", include_str!(r#\"{}\"#)),\n",
            rel_str, abs
        ));
        println!("cargo:rerun-if-changed={}", abs);
    }
    out.push_str("];\n");

    out.push_str("pub static TEST_ENTRIES: &[(&str, &str)] = &[\n");
    for path in &test_files {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .replace('\\', "/");
        let abs = path.display();
        out.push_str(&format!(
            "    (\"{}\", include_str!(r#\"{}\"#)),\n",
            name, abs
        ));
        println!("cargo:rerun-if-changed={}", abs);
    }
    out.push_str("];\n");

    out.push_str("pub static EXAMPLE_ENTRIES: &[(&str, &str)] = &[\n");
    for path in &example_files {
        let rel = path.strip_prefix(&examples_root).unwrap();
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let abs = path.display();
        out.push_str(&format!(
            "    (\"{}\", include_str!(r#\"{}\"#)),\n",
            rel_str, abs
        ));
        println!("cargo:rerun-if-changed={}", abs);
    }
    out.push_str("];\n");

    if readme_path.exists() {
        let abs = readme_path.display();
        out.push_str(&format!(
            "pub static README_CONTENT: &str = include_str!(r#\"{}\"#);\n",
            abs
        ));
        println!("cargo:rerun-if-changed={}", abs);
    } else {
        out.push_str("pub static README_CONTENT: &str = \"\";\n");
    }

    fs::write(dest, out).unwrap();
    println!("cargo:rerun-if-changed={}", examples_root.display());
}

fn sort_paths(paths: &mut Vec<PathBuf>) {
    paths.sort_by(|a, b| {
        let a_str = a.to_string_lossy();
        let b_str = b.to_string_lossy();
        a_str.cmp(&b_str)
    });
}

fn hash_stdlib_files(root: &Path, files: &[PathBuf]) -> String {
    let mut hash = FNV_OFFSET_BASIS;
    for path in files {
        let rel = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        fnv1a_update(&mut hash, rel.as_bytes());
        fnv1a_update(&mut hash, &[0]);
        let bytes = fs::read(path).unwrap_or_default();
        fnv1a_update(&mut hash, &bytes);
        fnv1a_update(&mut hash, &[0xff]);
    }
    format!("fnv1a64:{hash:016x}")
}

const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}

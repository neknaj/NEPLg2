use std::env;
use std::fs;
use std::path::PathBuf;

#[path = "../scripts/compiler_commit.rs"]
mod compiler_commit;
#[path = "../scripts/stdlib_analysis.rs"]
mod stdlib_analysis;
use stdlib_analysis::{collect_nepl_files, sort_paths};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    compiler_commit::emit();

    let stdlib_root = manifest_dir.join("../stdlib");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dest = out_dir.join("stdlib_entries.rs");

    let tests_root = stdlib_root.join("tests");
    let examples_root = manifest_dir.join("../examples");

    let mut std_files = stdlib_analysis::sources(&stdlib_root);
    let stdlib_hash = stdlib_analysis::emit(&stdlib_root, &mut std_files, &out_dir, None);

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

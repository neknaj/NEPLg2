use std::path::PathBuf;

#[path = "../scripts/compiler_commit.rs"]
mod compiler_commit;
#[path = "../scripts/stdlib_analysis.rs"]
mod stdlib_analysis;

fn main() {
    compiler_commit::emit();
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../stdlib");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let mut files = stdlib_analysis::sources(&root);
    stdlib_analysis::emit(&root, &mut files, &out, Some(&out.join("stdlib_checks.rs")));
}

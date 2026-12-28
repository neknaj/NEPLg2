//! 起動時に明示した作業ディレクトリとカレントディレクトリを区別する。

#![cfg(any(unix, windows))]

use std::fs;
use std::process::Command;

fn run(option: &str, source: &str) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("preopen");
    fs::create_dir(&root).unwrap();
    let seed = root.join("seed.txt");
    fs::write(&seed, "状態").unwrap();
    let input = temp.path().join("main.nepl");
    fs::write(&input, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_nepl-cli"))
        .env_remove("NEPL_STDLIB_ROOT")
        .current_dir(temp.path())
        .args(["--run", "--target", "wasi", option])
        .arg(&root)
        .arg("-i")
        .arg(&input)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "status: {}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read_to_string(&seed).unwrap(), "状態");
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    assert!(!temp.path().join("work").exists());
}

#[test]
fn work_dir_supports_the_same_program_as_node_wasi() {
    run("--wasi-work-dir", include_str!("../../tests/fixtures/fs/wasi_work.nepl"));
}

#[test]
fn read_only_preopen_prevents_replacing_the_file_and_returns_the_owner() {
    run(
        "--wasi-dir",
        r#"#entry main
#target wasi
#no_prelude
#import "std/fs/host" as host
#import "std/fs/os" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let result unwrap_err write host::directory "seed.txt" "replaced"
    let kind error_kind &result
    let fs into_owner result
    let value unwrap_ok %Result str VfsError read &fs "seed.txt"
    free fs
    assert_eq "状態" value
    match kind:
        VfsErrorKind::PermissionDenied: 0
        _: 1
"#,
    );
}

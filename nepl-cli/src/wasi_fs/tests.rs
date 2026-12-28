//! 実行ごとに新規作成した一時ディレクトリだけを操作する。

use super::*;
use crate::{run_wasm_bytes, Cli, WASI_ERRNO_FAULT};
use clap::Parser;
use std::fs;

fn work(path: &Path) -> DirectoryOptions {
    DirectoryOptions {
        wasi_work_dir: Some(path.to_owned()),
        ..Default::default()
    }
}

fn read_only(path: &Path) -> DirectoryOptions {
    DirectoryOptions {
        wasi_dir: Some(path.to_owned()),
        ..Default::default()
    }
}

fn call(options: &DirectoryOptions, source: &str) -> i32 {
    let wasm = wat::parse_str(source).expect("WAT");
    run_wasm_bytes(&wasm, CompileTarget::Wasi, Vec::new(), None, options).expect("WASI")
}

fn change(options: &DirectoryOptions, operation: &str, fd: i32, offset: i32) -> i32 {
    call(
        options,
        &format!(
            r#"(module
                (import "wasi_snapshot_preview1" "{operation}"
                  (func $change (param i32 i32 i32) (result i32)))
                (memory (export "memory") 1)
                (data (i32.const 64) "known")
                (func (export "main") (result i32)
                  (call $change (i32.const {fd}) (i32.const {offset}) (i32.const 5))))"#
        ),
    )
}

fn truncate(options: &DirectoryOptions, result_address: i32) -> i32 {
    call(
        options,
        &format!(
            r#"(module
                (import "wasi_snapshot_preview1" "path_open"
                  (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
                (memory (export "memory") 1)
                (data (i32.const 64) "known")
                (func (export "main") (result i32)
                  (call $open (i32.const 3) (i32.const 0) (i32.const 64) (i32.const 5)
                    (i32.const 9) (i64.const 64) (i64.const 64) (i32.const 0)
                    (i32.const {result_address}))))"#
        ),
    )
}

#[test]
fn options_select_at_most_one_preopen() {
    assert!(Cli::try_parse_from([
        "nepl-cli", "--run", "--wasi-dir", "reader", "--wasi-work-dir", "writer",
    ])
    .is_err());
    assert!(Cli::try_parse_from(["nepl-cli", "--wasi-dir", "reader"]).is_err());
    let options = Cli::try_parse_from(["nepl-cli", "--run"]).unwrap().wasi_directories;
    assert!(options.wasi_dir.is_none());
    assert!(options.wasi_work_dir.is_none());
}

#[test]
fn an_unavailable_preopen_never_falls_back_to_the_working_directory() {
    let temp = tempfile::tempdir().unwrap();
    let missing = temp.path().join("missing");
    let wasm = wat::parse_str(r#"(module (func (export "main") (result i32) (i32.const 0)))"#)
        .unwrap();
    for options in [read_only(&missing), work(&missing)] {
        let error = run_wasm_bytes(&wasm, CompileTarget::Wasi, Vec::new(), None, &options)
            .expect_err("the explicit preopen must exist");
        assert!(error.to_string().contains("failed to preopen WASI directory"));
    }
    assert!(!missing.exists());
}

#[test]
fn compatibility_mode_does_not_gain_directory_mutations() {
    let root = tempfile::tempdir().unwrap();
    let dir = Dir::open_ambient_dir(root.path(), cap_std::ambient_authority()).unwrap();
    let preopen = Preopen { dir, access: Access::Compatibility };
    fs::write(root.path().join("known"), b"preserved").unwrap();
    for operation in [
        Mutation::CreateDirectory,
        Mutation::UnlinkFile,
        Mutation::RemoveDirectory,
    ] {
        assert_eq!(preopen.change(operation, "known"), Err(WASI_ERRNO_NOTCAPABLE));
    }
    assert_eq!(fs::read(root.path().join("known")).unwrap(), b"preserved");
    assert!(path_open_mode(0, 0, WASI_RIGHT_FD_READ).is_err());
    assert!(path_open_mode(0, WASI_RIGHT_FD_READ, WASI_RIGHT_FD_WRITE).is_err());
}

#[test]
fn read_only_rejects_direct_imports_and_truncation() {
    let root = tempfile::tempdir().unwrap();
    let options = read_only(root.path());
    let known = root.path().join("known");
    fs::write(&known, b"original").unwrap();
    for operation in ["path_create_directory", "path_remove_directory", "path_unlink_file"] {
        assert_eq!(change(&options, operation, 3, 64), WASI_ERRNO_NOTCAPABLE);
    }
    assert_eq!(truncate(&options, 32), WASI_ERRNO_NOTCAPABLE);
    assert_eq!(fs::read(&known).unwrap(), b"original");
}

#[test]
fn validates_descriptor_and_memory_before_mutation() {
    let root = tempfile::tempdir().unwrap();
    let options = work(root.path());
    let known = root.path().join("known");
    fs::write(&known, b"original").unwrap();
    assert_eq!(change(&options, "path_unlink_file", 4, 64), WASI_ERRNO_BADF);
    assert_eq!(change(&options, "path_unlink_file", 3, 65535), WASI_ERRNO_FAULT);
    assert_eq!(truncate(&options, 65535), WASI_ERRNO_FAULT);
    assert_eq!(fs::read(&known).unwrap(), b"original");
}

#[test]
fn directory_updates_preserve_kind_and_nonempty_errors() {
    let root = tempfile::tempdir().unwrap();
    let options = work(root.path());
    let known = root.path().join("known");
    assert_eq!(change(&options, "path_create_directory", 3, 64), 0);
    assert_eq!(change(&options, "path_create_directory", 3, 64), WASI_ERRNO_EXIST);
    assert_eq!(change(&options, "path_unlink_file", 3, 64), WASI_ERRNO_ISDIR);
    let inside = known.join("item");
    fs::write(&inside, b"inside").unwrap();
    assert_eq!(change(&options, "path_remove_directory", 3, 64), WASI_ERRNO_NOTEMPTY);
    assert_eq!(fs::read(&inside).unwrap(), b"inside");
    fs::remove_file(&inside).unwrap();
    assert_eq!(change(&options, "path_remove_directory", 3, 64), 0);
    fs::write(&known, b"file").unwrap();
    assert_eq!(change(&options, "path_remove_directory", 3, 64), WASI_ERRNO_NOTDIR);
    assert_eq!(change(&options, "path_unlink_file", 3, 64), 0);
    assert_eq!(change(&options, "path_unlink_file", 3, 64), WASI_ERRNO_NOENT);
    assert!(!known.exists());
}

#[test]
fn invalid_names_are_rejected_before_host_access() {
    for name in ["", ".", "./", "known/.", "known/", "../known", "/known", "x:known", "a\\known", "known\0"] {
        assert!(entry_name(name).is_err(), "{name:?}");
    }
    assert!(relative(".").is_ok());
    assert!(entry_name("known/child").is_ok());
}

#[test]
fn readdir_preserves_partial_records_and_resumes_from_last_complete_cookie() {
    let entries = [
        DirEntryState { name: b"one".to_vec(), filetype: WASI_FILETYPE_REGULAR_FILE },
        DirEntryState { name: b"two".to_vec(), filetype: WASI_FILETYPE_DIRECTORY },
    ];
    let mut full = [0u8; 60];
    assert_eq!(abi::write_entries(&entries, 0, &mut full), Ok(54));
    assert_eq!(&full[24..27], b"one");
    assert_eq!(&full[51..54], b"two");
    for size in [0, 8, 24, 26, 27, 28, 50, 51, 52, 53, 54] {
        let mut partial = vec![0; size];
        assert_eq!(abi::write_entries(&entries, 0, &mut partial), Ok(size));
        assert_eq!(partial, &full[..size]);
    }
    let mut resumed = [0u8; 32];
    let cookie = i64::from_le_bytes(full[..8].try_into().unwrap());
    assert_eq!(abi::write_entries(&entries, cookie, &mut resumed), Ok(27));
    assert_eq!(&resumed[..27], &full[27..54]);
    assert_eq!(abi::write_entries(&entries, 2, &mut resumed), Ok(0));
    assert_eq!(abi::write_entries(&entries, -1, &mut resumed), Err(WASI_ERRNO_INVAL));
    assert_eq!(abi::write_entries(&entries, 3, &mut resumed), Err(WASI_ERRNO_INVAL));
}

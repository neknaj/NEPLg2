use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

const MAIN: &str = r#"#entry main
#target core
#no_prelude
#import "./child" as *
fn main %fn void i32 \void: answer
"#;
const VALID: &str = "#no_prelude\npub fn answer %fn void i32 \\void: 42\n";

fn invoke(dir: &TempDir, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_nepl-cli"));
    for name in [
        "NEPL_DISABLE_CHECK_CACHE",
        "NEPL_COMPILE_STAGE_TIMING",
        "NEPL_RESOURCE_PER_FUNCTION_TIMING",
        "NEPL_RESOURCE_OP_TIMING",
        "NEPL_BOOTSTRAP_PROOF_CACHE",
        "NEPL_STDLIB_ROOT",
    ] {
        cmd.env_remove(name);
    }
    cmd.args(["--verbose", "--check", "-i"])
        .arg(dir.path().join("例 1.nepl"))
        .args(args)
        .env("NEPL_CHECK_CACHE_DIR", dir.path().join("cache"))
        .env("NEPL_PROOF_CACHE_DIR", dir.path().join("proofs"))
        .envs(env.iter().copied())
        .output()
        .unwrap()
}

fn set_up() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("例 1.nepl"), MAIN).unwrap();
    fs::write(dir.path().join("child.nepl"), VALID).unwrap();
    dir
}

fn assert_check(output: Output, success: bool, hit: bool) {
    let log = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.success(), success, "{log}");
    assert_eq!(
        log.contains("pre-load exact --check cache hit"),
        hit,
        "{log}"
    );
    assert_eq!(log.contains("Creating Loader for path"), !hit, "{log}");
    if success {
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "Check successful"
        );
    }
}

fn cache_file(path: &Path) -> std::path::PathBuf {
    let mut files = fs::read_dir(path.join("cache")).unwrap();
    let file = files.next().unwrap().unwrap().path();
    assert!(files.next().is_none());
    assert_eq!(file.extension().unwrap(), "neplcheck");
    file
}

#[test]
fn auto_target_overrides_profiles_and_test_mode_have_separate_cache_keys() {
    let dir = set_up();
    for args in [
        &[][..],
        &["--target", "core"],
        &["--target", "core", "--test-mode"],
        &["--target", "core", "--profile", "release"],
        &["--target", "core", "--profile", "debug"],
        &["--target", "std"],
        &["--target", "llvm"],
        &["--target", "llvm-windows"],
    ] {
        assert_check(invoke(&dir, args, &[]), true, false);
        assert_check(invoke(&dir, args, &[]), true, true);
    }
    for name in [
        "NEPL_DISABLE_CHECK_CACHE",
        "NEPL_COMPILE_STAGE_TIMING",
        "NEPL_BOOTSTRAP_PROOF_CACHE",
    ] {
        assert_check(invoke(&dir, &[], &[(name, "1")]), true, false);
    }
    assert_check(invoke(&dir, &["--llvm-library"], &[]), false, false);
}

#[test]
fn a_same_size_edit_a_missing_dependency_and_a_broken_manifest_force_a_recheck() {
    let dir = set_up();
    let check = |ok, hit| assert_check(invoke(&dir, &[], &[]), ok, hit);
    check(true, false);
    check(true, true);
    let child = dir.path().join("child.nepl");
    let invalid = VALID.replace("42", "xx");
    assert_eq!(invalid.len(), VALID.len());
    fs::write(&child, invalid).unwrap();
    check(false, false);
    check(false, false);
    fs::remove_file(&child).unwrap();
    check(false, false);
    fs::write(&child, VALID.replace("42", "19")).unwrap();
    check(true, false);
    check(true, true);
    let file = cache_file(dir.path());
    let mut bytes = fs::read(&file).unwrap();
    bytes.pop();
    fs::write(&file, bytes).unwrap();
    check(true, false);
    check(true, true);
    fs::write(&file, b"neplcheck-v1\n").unwrap();
    check(true, false);
    check(true, true);
}

#[test]
fn an_unwritable_cache_does_not_turn_a_success_into_an_error() {
    let dir = set_up();
    fs::write(dir.path().join("cache"), b"not a directory").unwrap();
    assert_check(invoke(&dir, &[], &[]), true, false);
    assert_eq!(
        fs::read(dir.path().join("cache")).unwrap(),
        b"not a directory"
    );
}

#[cfg(unix)]
#[test]
fn identical_source_at_a_new_link_destination_re_resolves_relative_imports() {
    use std::os::unix::fs::symlink;
    let dir = set_up();
    let child = dir.path().join("child.nepl");
    let source = "#no_prelude\npub #import \"./dep\" as *\n";
    fs::write(&child, source).unwrap();
    fs::write(dir.path().join("dep.nepl"), VALID).unwrap();
    assert_check(invoke(&dir, &[], &[]), true, false);
    assert_check(invoke(&dir, &[], &[]), true, true);

    let other = dir.path().join("other");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("child.nepl"), source).unwrap();
    fs::remove_file(&child).unwrap();
    symlink(other.join("child.nepl"), &child).unwrap();
    assert_check(invoke(&dir, &[], &[]), false, false);
    fs::write(other.join("dep.nepl"), VALID).unwrap();
    assert_check(invoke(&dir, &[], &[]), true, false);
    fs::remove_file(other.join("dep.nepl")).unwrap();
    assert_check(invoke(&dir, &[], &[]), false, false);
}

#[test]
fn a_relative_import_from_the_parent_directory_can_be_reused() {
    let dir = set_up();
    let subdir = dir.path().join("subdir");
    fs::create_dir(&subdir).unwrap();
    fs::write(
        subdir.join("import.nepl"),
        "#no_prelude\npub #import \"../child\" as *\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("例 1.nepl"),
        MAIN.replace("./child", "./subdir/import"),
    )
    .unwrap();
    assert_check(invoke(&dir, &[], &[]), true, false);
    assert_check(invoke(&dir, &[], &[]), true, true);
    fs::write(dir.path().join("child.nepl"), VALID.replace("42", "xx")).unwrap();
    assert_check(invoke(&dir, &[], &[]), false, false);
}

#[cfg(unix)]
#[test]
fn an_intermediate_directory_before_parent_dir_can_change_resolution() {
    use std::os::unix::fs::symlink;
    let dir = set_up();
    let intermediate = dir.path().join("intermediate");
    fs::create_dir(&intermediate).unwrap();
    fs::write(
        dir.path().join("例 1.nepl"),
        MAIN.replace("./child", "./intermediate/../child"),
    )
    .unwrap();
    let check = || invoke(&dir, &[], &[("NEPL_DISABLE_PROOF_CACHE", "1")]);
    assert_check(check(), true, false);

    let other = dir.path().join("other");
    fs::create_dir_all(other.join("inner")).unwrap();
    fs::write(other.join("child.nepl"), VALID.replace("42", "xx")).unwrap();
    fs::remove_dir(&intermediate).unwrap();
    symlink(other.join("inner"), &intermediate).unwrap();
    assert_check(check(), false, false);
}

#[test]
fn every_partition_must_check_its_dependencies() {
    let dir = set_up();
    let mut imports = String::new();
    for i in 0..64 {
        let name = format!("dep{i:02}");
        fs::write(dir.path().join(format!("{name}.nepl")), VALID).unwrap();
        imports.push_str(&format!("#import \"./{name}\" as {name}\n"));
    }
    let main = dir.path().join("例 1.nepl");
    fs::write(
        &main,
        MAIN.replace("#no_prelude\n", &format!("#no_prelude\n{imports}")),
    )
    .unwrap();
    assert_check(invoke(&dir, &[], &[]), true, false);
    assert_check(invoke(&dir, &[], &[]), true, true);
    for index in [0, 20, 40, 63] {
        let child = dir.path().join(format!("dep{index:02}.nepl"));
        fs::write(&child, VALID.replace("42", "xx")).unwrap();
        assert_check(invoke(&dir, &[], &[]), false, false);
        fs::write(&child, VALID).unwrap();
        assert_check(invoke(&dir, &[], &[]), true, true);
    }
}

#[test]
fn a_manifest_from_another_command_cannot_replace_the_matching_one() {
    let dir = set_up();
    assert_check(invoke(&dir, &[], &[]), true, false);
    let plain = cache_file(dir.path());
    assert_check(invoke(&dir, &["--test-mode"], &[]), true, false);
    let other = fs::read_dir(dir.path().join("cache"))
        .unwrap()
        .map(|p| p.unwrap().path())
        .find(|p| *p != plain)
        .unwrap();
    fs::copy(other, plain).unwrap();
    assert_check(invoke(&dir, &[], &[]), true, false);
    assert_check(invoke(&dir, &[], &[]), true, true);
}

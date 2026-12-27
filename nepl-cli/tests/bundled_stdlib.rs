use std::fs;
use std::path::Path;
use std::process::Command;

fn compile(root: &Path, source: &Path, destination: &Path, bundled: bool) -> (Vec<u8>, [usize; 3]) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nepl-cli"));
    command
        .env_remove("NEPL_DISABLE_BUNDLED_ANALYSIS")
        .arg("--verbose")
        .arg("--stdlib-root")
        .arg(root)
        .arg("-i")
        .arg(source)
        .arg("-o")
        .arg(destination);
    if !bundled {
        command.env("NEPL_DISABLE_BUNDLED_ANALYSIS", "1");
    }
    let output = command.output().unwrap();
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{log}");
    let stats = log
        .lines()
        .find(|line| line.starts_with("DEBUG: stdlib outlines="))
        .expect("the loader must report its source and bundle counts")
        .split(", ")
        .map(|field| field.split_once('=').unwrap().1.parse::<usize>().unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    (fs::read(destination).unwrap(), stats)
}

#[test]
fn source_and_bundled_compilation_are_equivalent_and_respect_an_overridden_root() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("main.nepl");
    let out = temp.path().join("main.wasm");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../stdlib");
    fs::write(
        &source,
        r#"#entry main
#target core
#no_prelude
#import "core/math/i32" as *
fn main %fn void i32 \void: add 17 25
"#,
    )
    .unwrap();
    let (plain, [outlines, restored, parsed]) = compile(&root, &source, &out, false);
    assert_eq!((outlines, restored), (0, 0));
    assert!(parsed > 1);
    let (cached, [outlines, restored, remaining]) = compile(&root, &source, &out, true);
    assert_eq!(cached, plain);
    if option_env!("NEPL_NO_BUNDLED_STDLIB_ANALYSIS").is_none() {
        assert!(outlines > 0 && restored > 0);
        assert_eq!(remaining, 1);
    }
    assert_eq!(remaining + restored, parsed);

    let external = temp.path().join("stdlib");
    fs::create_dir_all(external.join("core/math")).unwrap();
    fs::create_dir_all(external.join("std")).unwrap();
    fs::write(
        external.join("core/math/i32.nepl"),
        "#no_prelude\npub fn add %fn i32 fn i32 i32 \\a\\b: 37\n",
    )
    .unwrap();
    let (overridden, counts) = compile(&external, &source, &out, true);
    assert_eq!(counts, [0, 0, 2]);
    assert_ne!(overridden, cached);
    assert_eq!(overridden, compile(&external, &source, &out, false).0);
}

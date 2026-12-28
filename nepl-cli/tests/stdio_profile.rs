//! 同一ソースを両 profile で実行し、標準出力と引数の評価を照合する。

use std::fs;
use std::process::Command;

#[test]
fn debug_calls_only_emit_in_debug_profile() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("main.nepl");
    fs::write(
        &input,
        r#"#entry main
#target std
#no_prelude
#import "std/stdio" as *

fn message %impure fn void str \void:
    print "A"
    "B"

fn main %impure fn void i32 \void:
    debug message
    debug_color AnsiColor::Red "C"
    debugln "D"
    debugln_color AnsiColor::Red "E"
    print "F"
    0
"#,
    )
    .unwrap();

    for (profile, expected) in [
        ("debug", "AB\x1b[31mC\x1b[0mD\n\x1b[31mE\x1b[0m\nF"),
        ("release", "AF"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_nepl-cli"))
            .env_remove("NEPL_STDLIB_ROOT")
            .current_dir(temp.path())
            .args(["--run", "--target", "wasi", "--profile", profile, "-i"])
            .arg(&input)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{profile} exited with {}. {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, expected.as_bytes(), "{profile}");
    }
}

//! NEPL の計算部分を RP2350 向けにコンパイルし、Rust の起動処理とリンクする。

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn run(command: &mut Command) {
    let status = command
        .status()
        .unwrap_or_else(|error| panic!("{command:?} を実行できない。{error}"));
    assert!(status.success(), "{command:?} が失敗した。{status}");
}

fn main() {
    assert_eq!(
        env::var("TARGET").unwrap(),
        "thumbv8m.main-none-eabihf",
        "RP2350 の Arm ターゲットを指定する必要がある。"
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let repo = root.ancestors().nth(3).unwrap();
    let compiler = env::var_os("NEPL_CLI")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            repo.join("target/debug/nepl-cli")
                .with_extension(env::consts::EXE_EXTENSION)
        });
    let clang = env::var_os("NEPL_LLVM_CLANG_BIN").unwrap_or_else(|| "clang".into());
    let base = out.join("transform");
    let object = base.with_extension("o");

    println!("cargo:rerun-if-env-changed=NEPL_CLI");
    println!("cargo:rerun-if-env-changed=NEPL_LLVM_CLANG_BIN");
    println!("cargo:rerun-if-changed={}", compiler.display());
    println!("cargo:rerun-if-changed={}", repo.join("stdlib").display());
    println!("cargo:rerun-if-changed=memory.x");
    println!("cargo:rerun-if-changed=transform.nepl");
    run(Command::new(compiler)
        .arg("--stdlib-root")
        .arg(repo.join("stdlib"))
        .args([
            "-i",
            "transform.nepl",
            "--target",
            "llvm",
            "--llvm-library",
            "--profile",
            "release",
            "-o",
        ])
        .arg(&base));
    run(Command::new(clang)
        .args([
            "--target=thumbv8m.main-none-eabihf",
            "-mcpu=cortex-m33",
            "-mthumb",
            "-ffreestanding",
            "-O2",
            "-c",
        ])
        .arg(base.with_extension("ll"))
        .arg("-o")
        .arg(&object));

    println!("cargo:rustc-link-search={}", root.display());
    println!("cargo:rustc-link-arg=-Tlink.x");
    println!("cargo:rustc-link-arg={}", object.display());
}

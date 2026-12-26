//! CLI と Web 版で配布するコンパイラのリビジョンを記録する。
use std::env;
use std::path::Path;
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn track(path: &str) -> bool {
    let Some(file) = git(&["rev-parse", "--git-path", path]) else {
        return false;
    };
    if !Path::new(&file).exists() {
        return false;
    }
    println!("cargo:rerun-if-changed={file}");
    true
}

fn revision() -> Option<String> {
    if let Ok(value) = env::var("NEPLG2_COMPILER_COMMIT") {
        if !value.trim().is_empty() {
            return Some(value.trim().to_string());
        }
    }

    // HEAD は作業ツリーごとに異なる。ブランチの参照は共通の Git ディレクトリにある。
    track("HEAD");
    if let Some(reference) = git(&["symbolic-ref", "-q", "HEAD"]) {
        if !track(&reference) {
            // pack-refs 後の更新で個別の参照ファイルが生成される場合も検出する。
            track("packed-refs");
            track("refs/heads");
        }
    }
    git(&["rev-parse", "--verify", "HEAD"])
}

pub fn emit() {
    println!("cargo:rerun-if-env-changed=NEPLG2_COMPILER_COMMIT");
    let commit = revision().unwrap_or_else(|| String::from("unknown"));
    println!("cargo:rustc-env=NEPLG2_COMPILER_COMMIT={commit}");
}

// Linux x86-64 の実際のファイルと標準出力で openat と fd_write の挙動を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { execFileSync }: typeof import("node:child_process") = require("node:child_process");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const os: typeof import("node:os") = require("node:os");
const { test }: typeof import("node:test") = require("node:test");

const root = path.resolve(__dirname, "..");
const wsl = process.platform === "win32" && process.env.NEPL_WSL_DISTRO;
const linux = process.platform === "linux" && process.arch === "x64";
const cli = process.env.NEPL_CLI ?? path.join(root, "target", "debug", process.platform === "win32" ? "nepl-cli.exe" : "nepl-cli");

const program = String.raw`#entry main
#indent 4
#target std
#import "std/fs/fd" as *
#import "std/fs/dir/open" as *
#import "std/fs/constants" as *
#import "std/fs/error" as *
#import "core/option" as *
#import "core/test" as *
#import "platforms/stdio" as platform
#import "std/fs/read/fd" as *
#import "std/fs/write/fd" as *
#import "std/stdio/write/fd" as console
#import "core/result" as *
#import "core/math" as *
#import "alloc/io/bytebuf" as *

fn main %impure fn void i32 \void:
    let dir unwrap_ok fs_open_with_flags_raw_errno "." fs_oflags_directory fs_right_fd_readdir
    unwrap_ok fs_close_raw_errno dir
    let parent unwrap_ok fs_open_dir_raw_errno "未作成/../."
    unwrap_ok fs_close_raw_errno parent
    assert_eq 54 unwrap_err fs_open_with_flags_raw_errno "input" fs_oflags_directory fs_right_fd_readdir
    assert_eq 44 unwrap_err fs_open_with_flags_raw_errno "absent" fs_oflags_directory fs_right_fd_readdir
    let missing unwrap_err fs_open_read "absent"
    assert_eq 44 unwrap fs_error_errno &missing
    assert is_none fs_error_std_error &missing
    let bad_read unwrap_err fs_read_fd_bytes -1
    assert_eq 8 unwrap fs_error_errno &bad_read
    let bad_write unwrap_err fs_write_fd_bytes -1 unwrap_ok from_str "X"
    assert_eq 8 unwrap fs_error_errno &bad_write
    assert_eq 8 unwrap_err fs_close_raw_errno -1
    assert_eq 21 platform::fd_read -1 -1 1 -1
    assert_eq 28 platform::fd_write -1 -1 -1 -1
    let wrong_rights unwrap_err fs_open_with_flags_raw_errno "input" fs_oflags_create_truncate fs_right_fd_read
    let nul unwrap_err fs_open_write_raw_errno "input\x00extra"
    let invalid_dir unwrap_err fs_open_dir_raw_errno "input\x00extra"
    let outside unwrap_err fs_open_read_raw_errno "入力/../../input"
    let invalid_write unwrap_err fs_open_write_raw_errno "input/"
    let source unwrap_ok fs_open_read_raw_errno "未作成/.././input"
    let data unwrap_ok fs_read_fd_bytes_raw_errno source
    unwrap_ok fs_close_raw_errno source
    unwrap_ok console::write_fd 1 data
    let dest unwrap_ok fs_open_write_raw_errno "./未作成/../output"
    unwrap_ok fs_write_fd_bytes_raw_errno dest unwrap_ok from_str "短"
    unwrap_ok fs_close_raw_errno dest
    let file_errors and eq wrong_rights 28 and eq nul 28 eq invalid_write 28
    let path_errors and eq invalid_dir 76 eq outside 76
    if and file_errors path_errors 0 1`;

test("Linux open flags preserve file contents and handle explicit truncation", {
    skip: !linux && !wsl && "run on x86-64 Linux or set NEPL_WSL_DISTRO",
}, () => {
    const artifacts = process.env.NEPL_TEST_ARTIFACTS;
    const tempRoot = artifacts ? path.resolve(artifacts) : os.tmpdir();
    const cwd = fs.mkdtempSync(path.join(tempRoot, "linux-io-"));
    const options = { cwd, timeout: 60_000, windowsHide: true };
    function runLinux(command: string, args: string[]) {
        if (wsl) {
            return execFileSync("wsl.exe", ["--distribution", wsl, "--exec", command, ...args], options);
        }
        return execFileSync(command, args, options);
    }
    try {
        fs.writeFileSync(path.join(cwd, "main.nepl"), program, "utf8");
        const original = Buffer.from("保存\0AあB\n");
        fs.writeFileSync(path.join(cwd, "input"), original);
        execFileSync(cli, [
            "--stdlib-root", path.join(root, "stdlib"),
            "-i", "main.nepl", "--target", "llvm", "--profile", "release", "--emit", "llvm", "-o", "main",
        ], options);
        for (const opt of ["-O0", "-O2"]) {
            fs.writeFileSync(path.join(cwd, "output"), "この内容を切り詰める。", "utf8");
            execFileSync(process.env.CLANG ?? "clang", [
                "--target=x86_64-unknown-linux-gnu", "-Wno-override-module", opt, "-c", "main.ll", "-o", "main.o",
            ], options);
            runLinux("cc", ["-no-pie", "main.o", "-o", "test-io"]);
            assert.deepEqual(runLinux("./test-io", []), original);
            assert.deepEqual(fs.readFileSync(path.join(cwd, "input")), original);
            assert.ok(!fs.existsSync(path.join(cwd, "absent")));
            assert.equal(fs.readFileSync(path.join(cwd, "output"), "utf8"), "短");
        }
    } finally {
        if (artifacts) {
            console.log("Linux I/O test files", cwd);
        } else {
            const temp = fs.realpathSync.native(cwd);
            assert.equal(path.dirname(temp), fs.realpathSync.native(tempRoot));
            assert.ok(path.basename(temp).startsWith("linux-io-"));
            fs.rmSync(temp, { recursive: true, force: true, maxRetries: 5 });
        }
    }
});

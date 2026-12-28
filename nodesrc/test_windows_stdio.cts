// 同じ NEPL の標準入出力を両方の LLVM ターゲットで生成し、Windows では実行結果も検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { execFileSync, spawnSync }: typeof import("node:child_process") = require("node:child_process");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const os: typeof import("node:os") = require("node:os");
const { test }: typeof import("node:test") = require("node:test");

const root = path.resolve(__dirname, "..");
const windows = process.platform === "win32" && process.arch === "x64";
const cli = process.env.NEPL_CLI ?? path.join(root, "target", "debug", process.platform === "win32" ? "nepl-cli.exe" : "nepl-cli");

const program = String.raw`#entry main
#indent 4
#target std
#no_prelude
#import "std/stdio" as *
#import "platforms/stdio" as platform
#import "core/result" as *
#import "core/test" as *
#import "core/mem/allocator" as memory

fn main %impure fn void i32 \void:
    assert_eq 21 platform::fd_read -1 -1 1 -1
    assert_eq 28 platform::fd_write -1 -1 -1 -1
    let reported unwrap_ok memory::alloc 4
    assert_eq 21 platform::fd_read -1 -1 1 reported
    assert_eq 28 platform::fd_write -1 1 -1 reported
    assert_eq 0 platform::fd_write -1 67108864 0 reported
    assert_eq 21 platform::fd_read -1 1 1 -1
    assert_eq 28 platform::fd_read -1 1 8388609 reported
    assert_eq 28 platform::fd_write -1 1 2147483647 reported
    assert_eq 21 platform::fd_write -1 1 1 67108861
    unwrap_ok memory::dealloc reported 4
    let _ unwrap_err write_fd -1 65
    let data unwrap_ok stdio_read_all_bytes_result
    unwrap_ok write_stdout data
    unwrap_ok write_stderr "記録\n"
    0
`;

const uninitialized = String.raw`#entry main
#indent 4
#target std
#no_prelude
#import "platforms/stdio" as platform
#import "core/result" as *
#import "core/mem/allocator" as memory

fn main %impure fn void i32 \void:
    let reported unwrap_ok memory::alloc 4
    let iovs unwrap_ok memory::alloc 8
    let _ platform::fd_write -1 iovs 1 reported
    unwrap_ok memory::dealloc iovs 8
    unwrap_ok memory::dealloc reported 4
    0
`;

test("LLVM の標準入出力は出力先 OS の API だけを参照する", async t => {
    const artifacts = process.env.NEPL_TEST_ARTIFACTS;
    const tempRoot = artifacts ? path.resolve(artifacts) : os.tmpdir();
    const cwd = fs.mkdtempSync(path.join(tempRoot, "windows-stdio-"));
    const options = { cwd, timeout: 60_000, windowsHide: true };
    t.after(() => {
        if (artifacts) {
            console.log("Windows stdio test files", cwd);
        } else {
            const temp = fs.realpathSync.native(cwd);
            assert.equal(path.dirname(temp), fs.realpathSync.native(tempRoot));
            assert.ok(path.basename(temp).startsWith("windows-stdio-"));
            fs.rmSync(temp, { recursive: true, force: true, maxRetries: 5 });
        }
    });
    fs.writeFileSync(path.join(cwd, "main.nepl"), program, "utf8");
    function compile(target: string) {
        execFileSync(cli, [
            "--stdlib-root", path.join(root, "stdlib"),
            "-i", "main.nepl", "--target", target, "--profile", "release", "--emit", "llvm", "-o", target,
        ], options);
        return fs.readFileSync(path.join(cwd, target + ".ll"), "utf8");
    }
    const linux = compile("llvm");
    const win = compile("llvm-windows");
    await t.test("転送する iovec が未初期化の場合は呼び出し箇所を診断する", () => {
        fs.writeFileSync(path.join(cwd, "uninitialized.nepl"), uninitialized, "utf8");
        const result = spawnSync(cli, [
            "--stdlib-root", path.join(root, "stdlib"),
            "-i", "uninitialized.nepl", "--target", "llvm", "--profile", "release", "--emit", "llvm", "-o", "uninitialized",
        ], { ...options, encoding: "utf8" });
        assert.ifError(result.error);
        assert.equal(result.status, 1, result.stderr);
        assert.match(result.stderr, /\[resource\.cell\.uninit\]/);
        const origin = Buffer.from(uninitialized).indexOf("platform::fd_write");
        assert.ok(origin >= 0);
        assert.ok(result.stderr.includes("file=0, start=" + origin + ", end=" + (origin + "platform::fd_write".length)), result.stderr);
    });
    assert.match(win, /^target triple = "x86_64-pc-windows-msvc"/m);
    for (const symbol of ["syscall", "__errno_location"]) {
        const pattern = new RegExp('@"?' + symbol + '"?\\(');
        assert.match(linux, pattern);
        assert.doesNotMatch(win, pattern);
    }
    for (const symbol of ["GetStdHandle", "ReadFile", "WriteFile", "GetLastError"]) {
        const pattern = new RegExp('@"?' + symbol + '"?\\(');
        assert.match(win, pattern);
        assert.doesNotMatch(linux, pattern);
    }
    await t.test("Windows x64 のパイプとファイルでバイト列と終端を保持する", {
        skip: !windows && "Windows x64 の実行環境が必要",
    }, () => {
        const exe = path.join(cwd, "echo.exe");
        const binary = Buffer.concat([Buffer.from("A\0B\x1a\r\n雪\n"), Buffer.from([0x80, 0xff, 0])]);
        const stderr = Buffer.from("記録\n");
        for (const opt of ["-O0", "-O2"]) {
            execFileSync(process.env.CLANG ?? "clang", [
                "--target=x86_64-pc-windows-msvc", opt, "llvm-windows.ll", "-Xlinker", "kernel32.lib", "-o", exe,
            ], options);
            for (const input of [Buffer.alloc(0), binary, Buffer.alloc(65537, 0x41)]) {
                const result = spawnSync(exe, [], { ...options, input });
                assert.ifError(result.error);
                assert.equal(result.status, 0);
                assert.deepEqual(result.stdout, input);
                assert.deepEqual(result.stderr, stderr);
            }
            const source = path.join(cwd, "input.bin");
            const dest = path.join(cwd, "output.bin");
            fs.writeFileSync(source, binary);
            const input = fs.openSync(source, "r");
            try {
                const output = fs.openSync(dest, "w");
                try {
                    const result = spawnSync(exe, [], { ...options, stdio: [input, output, "pipe"] });
                    assert.ifError(result.error);
                    assert.equal(result.status, 0);
                    assert.deepEqual(result.stderr, stderr);
                } finally {
                    fs.closeSync(output);
                }
            } finally {
                fs.closeSync(input);
            }
            assert.deepEqual(fs.readFileSync(dest), binary);
        }
    });
});

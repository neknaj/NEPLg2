const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const fs: typeof import("node:fs") = require("node:fs");
const os: typeof import("node:os") = require("node:os");
const path: typeof import("node:path") = require("node:path");
const { runCommand, llvmProgramTrapped, buildLlvmRunResult } = require("./tests.js");
const { wslTarget } = require("./llvm_wsl.cts");

test("UTF-8 survives a process output chunk boundary", async () => {
    const child = await runCommand(process.execPath, ["-e", `
        const bytes = Buffer.from("漢字");
        process.stdout.write(bytes.subarray(0, 2));
        process.stderr.write(bytes.subarray(0, 4));
        setTimeout(() => {
            process.stdout.write(bytes.subarray(2));
            process.stderr.write(bytes.subarray(4));
        }, 40);
    `]);
    assert.equal(child.code, 0);
    assert.equal(child.stdout, "漢字");
    assert.equal(child.stderr, "漢字");
});

test("a WSL service error is never a program exit or an expected trap", async () => {
    const detail = "Error code: Wsl/Service/E_UNEXPECTED";
    const target = wslTarget("offline", async (cmd: string, args: string[], options: { env: NodeJS.ProcessEnv }) => {
        assert.equal(cmd, "wsl.exe");
        assert.deepEqual(args.slice(0, 3), ["--distribution", "offline", "--exec"]);
        assert.equal(options.env.WSL_UTF8, "1");
        return { code: 1, signal: null, stdout: detail, stderr: "" };
    });
    const result = await target.execute("missing.bin", [], "", 1000);
    assert.equal(result.stdout, "");
    for (const tags of [[], ["should_panic"]]) {
        const outcome = buildLlvmRunResult({ tags }, 0, "out.ll", "missing.bin", result, Date.now());
        assert.equal(outcome.ok, false);
        assert.equal(outcome.status, "error");
        assert.ok(outcome.error.includes(detail));
    }
});

const distro = process.platform === "win32" && process.env.NEPL_WSL_DISTRO;

test("WSL keeps arguments, standard streams, exit status and signals separate", {
    skip: !distro && "requires Windows and NEPL_WSL_DISTRO",
    timeout: 90000,
}, async () => {
    const target = wslTarget(distro, runCommand);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "nepl llvm 試験 "));
    const ll = path.join(dir, "case.ll");
    const exe = path.join(dir, "case.bin");
    try {
        fs.writeFileSync(ll, `declare i32 @puts(ptr)
declare i32 @getchar()
declare i32 @putchar(i32)
declare void @llvm.trap()
define i32 @main(i32 %argc, ptr %argv) {
entry:
  switch i32 %argc, label %loop [ i32 1, label %trap
                                  i32 2, label %echo ]
trap:
  call void @llvm.trap()
  unreachable
echo:
  %addr = getelementptr ptr, ptr %argv, i64 1
  %arg = load ptr, ptr %addr
  %p = call i32 @puts(ptr %arg)
  %c = call i32 @getchar()
  %n = call i32 @putchar(i32 %c)
  ret i32 132
loop:
  br label %loop
}
`, "utf8");
        const link = await target.link(process.env.NEPL_LLVM_CLANG_BIN ?? "clang", ll, exe);
        assert.equal(link.code, 0, link.stderr);
        const arg = "日本語 a b $HOME *";
        const normal = await target.execute(exe, [arg], "!", 10000);
        assert.equal(normal.code, 132, normal.stderr);
        assert.equal(normal.signal, null);
        assert.equal(normal.stdout, arg + "\n!");
        assert.equal(normal.stderr, "");
        assert.equal(llvmProgramTrapped(normal), false);
        const trap = await target.execute(exe, [], "", 10000);
        assert.equal(trap.code, null, trap.stderr);
        assert.equal(trap.signal, "SIGILL");
        assert.equal(llvmProgramTrapped(trap), true);
        const timeout = await target.execute(exe, ["a", "b"], "", 150);
        assert.equal(timeout.timeout?.after_ms, 150);
        assert.equal(llvmProgramTrapped(timeout), false);
    } finally {
        const resolved = fs.realpathSync.native(dir);
        assert.equal(path.dirname(resolved), fs.realpathSync.native(os.tmpdir()));
        assert.ok(path.basename(resolved).startsWith("nepl llvm 試験 "));
        fs.rmSync(resolved, { recursive: true, force: true, maxRetries: 4 });
    }
});

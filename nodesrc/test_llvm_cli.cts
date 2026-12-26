#!/usr/bin/env node
const { test }: typeof import("node:test") = require("node:test");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const os: typeof import("node:os") = require("node:os");
const path: typeof import("node:path") = require("node:path");
const { cliArtifact, buildCli, withCliCopy }: import("./llvm_cli.cts").LlvmCli = require("./llvm_cli.cts");

test("Cargo の出力から nepl-cli の実行ファイルを特定する", async () => {
    const bin = { reason: "compiler-artifact", target: { name: "nepl-cli", kind: ["bin"] }, executable: "/tmp/bin dir/nepl-cli" };
    const ignored = [
        JSON.stringify({ ...bin, executable: null }),
        JSON.stringify({ ...bin, target: { name: "nepl-cli", kind: ["custom-build"] } }),
        JSON.stringify({ ...bin, target: { name: "other", kind: ["bin"] } }),
    ].join("\r\n");
    assert.throws(() => cliArtifact(ignored), /did not report/);
    assert.equal(cliArtifact(ignored + "\r\n" + JSON.stringify(bin)), bin.executable);
    await assert.rejects(buildCli("other"), /NEPL_LLVM_CLI_PROFILE/);
});

test("並行検査中のビルドの置換と検査失敗が他の実行ファイルに影響しない", async t => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "nepl-cli-copy-"));
    t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
    const exe = path.join(dir, "nepl-cli.exe");
    fs.writeFileSync(exe, "first");
    await withCliCopy(exe, async first => {
        assert.equal(path.dirname(first), dir);
        assert.equal(path.extname(first), ".exe");
        fs.writeFileSync(exe, "second");
        await assert.rejects(withCliCopy(exe, async second => {
            assert.notEqual(first, second);
            assert.equal(fs.readFileSync(first, "utf8"), "first");
            assert.equal(fs.readFileSync(second, "utf8"), "second");
            throw new Error("LLVM worker failed");
        }), /LLVM worker failed/);
        assert.equal(fs.readFileSync(first, "utf8"), "first");
    });
    assert.deepEqual(fs.readdirSync(dir), ["nepl-cli.exe"]);
    assert.equal(fs.readFileSync(exe, "utf8"), "second");
});

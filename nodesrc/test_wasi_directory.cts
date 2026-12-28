#!/usr/bin/env node

// run_test.js の作業ディレクトリを試験ごとに分離し、node:wasi の既存の配線で実行する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { spawnSync }: typeof import("node:child_process") = require("node:child_process");
const fs: typeof import("node:fs") = require("node:fs");
const os: typeof import("node:os") = require("node:os");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { WASI }: typeof import("node:wasi") = require("node:wasi");

// Node.js の uvwasi は一部の OS で fd_readdir に ENOSYS を返す。
// 同じ試験用ルートに対するホストの応答を、NEPL の実行とは独立に確認する。
function directoryStatus(root: string): number {
    const wasi = new WASI({ version: "preview1", preopens: { "/": root }, returnOnExit: true });
    const memory = new WebAssembly.Memory({ initial: 1 });
    wasi.initialize({ exports: { memory } });
    try {
        const status: number = wasi.wasiImport.fd_readdir(3, 8, 4096, 0n, 0);
        assert.ok(status === 0 || status === 52, "fd_readdir failed with errno " + status);
        if (status === 0) {
            const used = new DataView(memory.buffer).getUint32(0, true);
            assert.ok(used > 0 && used <= 4096, "the preopened directory contains seed.txt");
        }
        return status;
    } finally {
        assert.equal(wasi.wasiImport.fd_close(3), 0);
    }
}

test("Node.js の WASI で作成と削除を行い、列挙結果または未対応の診断を確認する", t => {
    const project = path.resolve(__dirname, "..");
    const file = path.join(project, "tests", "fixtures", "fs", "wasi_work.nepl");
    const source = fs.readFileSync(file, "utf8");
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "nepl-wasi-directory-"));
    const seed = path.join(root, "seed.txt");
    try {
        fs.writeFileSync(seed, "状態", { encoding: "utf8", flag: "wx" });
        const expected = directoryStatus(root);
        t.diagnostic(expected === 0 ? "fd_readdir は列挙に対応する" : "fd_readdir は ENOSYS を返す");
        const env = {
            ...process.env,
            NEPL_STDLIB_ROOT: path.resolve(process.env.NEPL_STDLIB_ROOT ?? path.join(project, "stdlib")),
        };
        const child = spawnSync(process.execPath, [path.join(__dirname, "run_test.js")], {
            cwd: root,
            env,
            windowsHide: true,
            encoding: "utf8",
            input: JSON.stringify({
                id: "wasi_work",
                source,
                file,
                distHint: path.resolve(process.env.NEPL_DIST ?? project),
                expected_exit_code: expected,
            }),
        });
        assert.ifError(child.error);
        assert.equal(child.status, 0, child.stdout + child.stderr);
        const reply = JSON.parse(child.stdout);
        assert.equal(reply.ok, true);
        assert.equal(reply.runtime.runner, "node-wasi");
        assert.equal(reply.exit_code, expected);
        assert.equal(fs.readFileSync(seed, "utf8"), "状態");
        assert.deepEqual(fs.readdirSync(root).sort(), ["seed.txt", "tmp"]);
    } finally {
        // 例が途中で失敗した場合にも、この試験が使用する項目だけを解放する。
        for (const entry of ["work/item", "work/copy", "seed.txt"]) {
            const target = path.join(root, entry);
            if (fs.existsSync(target)) fs.unlinkSync(target);
        }
        for (const entry of ["work", "tmp"]) {
            const target = path.join(root, entry);
            if (fs.existsSync(target)) fs.rmdirSync(target);
        }
        fs.rmdirSync(root);
    }
});

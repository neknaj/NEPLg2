#!/usr/bin/env node
const { test }: typeof import("node:test") = require("node:test");
const { join }: typeof import("node:path") = require("node:path");
const { tmpdir }: typeof import("node:os") = require("node:os");
const fs: typeof import("node:fs") = require("node:fs");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { runSingle } = require("./run_test.js");
const { loadCompilerFromDist } = require("./compiler_loader.js");

for (const stage of ["stats", "prewarm", "compile"]) {
    test(`${stage} のトラップを compile_fail の成功として扱わず、次の検査でインスタンスを更新する`, async t => {
        const directory = fs.mkdtempSync(join(tmpdir(), "nepl-runner-"));
        t.after(() => fs.rmSync(directory, { recursive: true, force: true }));
        const forced = process.env.NEPL_RUN_TEST_FORCE_STDLIB_VFS;
        delete process.env.NEPL_RUN_TEST_FORCE_STDLIB_VFS;
        t.after(() => {
            if (forced !== undefined) process.env.NEPL_RUN_TEST_FORCE_STDLIB_VFS = forced;
        });
        const wasmPath = join(directory, "nepl-web-test_bg.wasm");
        fs.writeFileSync(wasmPath, new Uint8Array());
        const future = new Date(Date.now() + 60_000);
        fs.utimesSync(wasmPath, future, future);
        fs.writeFileSync(join(directory, "package.json"), '{"type":"module"}');
        fs.writeFileSync(join(directory, "nepl-web-test.js"), `
            export function initSync() {}
            export const calls = [];
            function observe(operation) {
                calls.push(operation);
                if (!import.meta.url.includes("?instance=") && operation === "${stage}") {
                    throw new WebAssembly.RuntimeError("unexpected compiler trap");
                }
            }
            export class CompilerSession {
                loader_cache_stats_json() { observe("stats"); return "{}"; }
                prewarm_loader_cache_for_source() { observe("prewarm"); return 1; }
                compile_source() { observe("compile"); throw new Error("type error"); }
            }
        `);
        const loaded = await loadCompilerFromDist(directory);
        loaded.meta.compilerSession = new loaded.api.CompilerSession();
        const api = loaded.api;
        const req = { id: "trap", tags: ["compile_fail"], source: "invalid" };
        const failure = await runSingle(req, loaded);
        assert.equal(failure.ok, false);
        assert.equal(failure.status, "error");
        assert.equal(failure.phase, "compile");
        assert.equal(failure.compiler_trapped, true);
        assert.match(failure.error, /unexpected compiler trap/);
        assert.equal(api.calls.at(-1), stage);
        assert.equal(api.calls.filter((name: string) => name === stage).length, 1);
        const next = await runSingle(req, loaded);
        assert.equal(next.ok, true, JSON.stringify(next));
        assert.match(next.compile_error, /type error/);
        assert.notEqual(loaded.api, api);
        const same = await loadCompilerFromDist(directory);
        assert.equal(same.api, loaded.api);
    });
}

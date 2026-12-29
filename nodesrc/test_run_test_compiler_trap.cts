#!/usr/bin/env node
const { test }: typeof import("node:test") = require("node:test");
const { join }: typeof import("node:path") = require("node:path");
const { tmpdir }: typeof import("node:os") = require("node:os");
const fs: typeof import("node:fs") = require("node:fs");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { runSingle } = require("./run_test.js");
const { loadCompilerFromDist, compilerIsInvalid, compilerSessionScope, invalidateCompiler } = require("./compiler_loader.js");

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

test("トラップ復旧時の同じ Wasm に対する JS の不一致", async t => {
    const directory = fs.mkdtempSync(join(tmpdir(), "nepl-compiler-recovery-"));
    t.after(() => fs.rmSync(directory, { recursive: true, force: true }));
    fs.writeFileSync(join(directory, "package.json"), '{"type":"module"}');
    fs.writeFileSync(join(directory, "nepl-web-base_bg.wasm"), new Uint8Array());
    function publish(hash: string) {
        fs.writeFileSync(join(directory, `nepl-web-${hash}.js`), "export function initSync() {}");
        fs.writeFileSync(join(directory, "index.html"),
            `<link rel="modulepreload" href="nepl-web-${hash}.js"><link rel="preload" href="nepl-web-base_bg.wasm">`);
    }
    publish("first");
    const loaded = await loadCompilerFromDist(directory);
    invalidateCompiler(loaded.api);
    publish("next");
    const result = await runSingle({ id: "reload", source: "" }, loaded);
    assert.equal(result.status, "error");
    assert.match(result.error, /compiler artifact changed/);
    assert.equal(loaded.meta.jsFile, "nepl-web-first.js");
});

for (const failure of [new RangeError("stack overflow"), new WebAssembly.RuntimeError("unreachable")]) {
    test(failure.name + " の後は再入を避け、初発の例外を保持する", () => {
        const calls: string[] = [];
        const api = {
            CompilerSession: class {
                compile() {
                    calls.push("compile");
                    throw failure;
                }
                free() {
                    calls.push("free");
                    throw new Error("borrowed");
                }
            },
        };
        const scope = compilerSessionScope(api);
        const original = (error: unknown) => error === failure;
        assert.throws(() => {
            try {
                scope.invoke(() => scope.session.compile());
            } finally {
                scope.free();
            }
        }, original);
        assert.equal(compilerIsInvalid(api), true);
        assert.throws(() => scope.invoke(() => calls.push("next")), original);
        assert.throws(scope.assertActive, original);
        assert.deepEqual(calls, ["compile"]);
    });
}

test("通常の診断と生成物のトラップではコンパイラを解放する", () => {
    let released = 0;
    const api = { CompilerSession: class { free() { released++; } } };
    const scope = compilerSessionScope(api);
    const diagnostic = new Error("type error");
    const guest = new WebAssembly.RuntimeError("guest trap");
    assert.throws(() => {
        try {
            assert.throws(() => scope.invoke(() => { throw diagnostic; }), (e: unknown) => e === diagnostic);
            scope.assertActive();
            throw guest;
        } finally {
            scope.free();
        }
    }, (e: unknown) => e === guest);
    assert.equal(compilerIsInvalid(api), false);
    assert.equal(released, 1);
});

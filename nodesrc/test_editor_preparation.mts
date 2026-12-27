import { strict as assert } from "node:assert";
import { createRequire } from "node:module";
import { test } from "node:test";
import { preparedRun, trackPreparation } from "../web/src/runtime/prepared-run.ts";

const require = createRequire(import.meta.url);
const { loadCompilerFromCandidates } = require("./compiler_loader.js");
const { candidateDistDirs } = require("./util_paths.js");

test("通常のコンパイルと編集中の解析で検査結果と Wasm が一致する", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const analysis = new api.CompilerSession();
    const compiler = new api.CompilerSession();
    const path = "/src/main.nepl";
    const source = `#entry main
#target core
#no_prelude
#import "./value" as *
fn main %fn void i32 \\void: value
`;
    const lookup = (value: string) => ({ "/src/value.nepl": `pub fn value %fn void i32 \\void: ${value}\n` });
    try {
        for (const n of [7, 23, -1]) {
            const vfs = lookup(String(n));
            const result = analysis.analyze_and_prepare_with_vfs(path, source, vfs);
            const { prepared_wasm, ...semantics } = result;
            assert.equal(semantics.ok, true, JSON.stringify(semantics.diagnostics));
            assert.ok(prepared_wasm instanceof Uint8Array);
            assert.deepEqual(semantics, api.analyze_semantics_with_vfs(path, source, vfs));
            const expected = compiler.compile_outputs_with_vfs(path, source, vfs, "wasm", false);
            assert.deepEqual(prepared_wasm, expected.wasm);
            const module = await WebAssembly.compile(prepared_wasm);
            const main = new WebAssembly.Instance(module).exports.main as () => number;
            assert.equal(main(), n);
        }
        for (const vfs of [lookup("false"), {}, lookup("undefined_name")]) {
            const failed = analysis.analyze_and_prepare_with_vfs(path, source, vfs);
            assert.equal(failed.ok, false);
            assert.equal(failed.prepared_wasm, undefined);
            assert.ok(failed.diagnostics.length > 0);
        }
        const library = analysis.analyze_and_prepare_with_vfs("/lib.nepl", "#no_prelude\npub fn id %fn i32 i32 \\x: x\n", {});
        assert.equal(library.ok, true);
        assert.equal(library.prepared_wasm, undefined);
    } finally {
        analysis.free();
        compiler.free();
    }
});

test("準備中の結果を共有し、依存先と設定が異なる要求を除外する", async () => {
    const workspace = {};
    const compiler = { moduleUrl: "compiler.js", wasmUrl: "compiler.wasm" };
    const snapshot = { "/test.nepl": "unsaved", "/other.nepl": "first" };
    const request = {
        entryPath: "/test.nepl", compiler, source: "unsaved", compileVfsData: snapshot,
        compilerMode: "rust", emitValues: ["wasm"], attachSource: false,
    };
    const wasm = Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0);
    const output = { wasm, module: new WebAssembly.Module(wasm) };
    const input = { compiler, text: request.source, path: request.entryPath, vfsSnapshot: snapshot };
    const pending = Promise.resolve({ prepared: output });
    trackPreparation(workspace, input, pending);
    const first = preparedRun(workspace, request);
    assert.ok(first);
    assert.equal(preparedRun(workspace, request), first);
    assert.equal(await first, output);
    assert.equal(preparedRun({}, request), null);
    for (const fields of [
        { entryPath: "/other.nepl" }, { source: "saved" }, { compiler: { ...compiler, moduleUrl: "new.js" } },
        { compiler: { ...compiler, wasmUrl: "other.wasm" } }, { compilerMode: "selfhost" },
        { compileVfsData: {} }, { compileVfsData: { ...snapshot, "/new.nepl": "data" } },
        { compileVfsData: { ...snapshot, "/other.nepl": "second" } },
        { emitValues: ["wasm", "wat"] }, { attachSource: true },
    ]) assert.equal(preparedRun(workspace, { ...request, ...fields }), null);
    trackPreparation(workspace, input, Promise.resolve({}));
    assert.equal(await preparedRun(workspace, request), null);
});

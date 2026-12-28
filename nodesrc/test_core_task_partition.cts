#!/usr/bin/env node
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

test("分割した平方和の例はホスト関数を使わず全範囲の平方和を返す", () => {
    const file = path.join(__dirname, "../examples/embedded/task_partition.nepl");
    const module = compile(fs.readFileSync(file, "utf8"));
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const { main } = new WebAssembly.Instance(module, {}).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(), 285);
});

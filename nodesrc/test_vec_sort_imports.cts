#!/usr/bin/env node
// 公開モジュールの再公開に頼らず、各実装の import だけで型検査できることを確かめる。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

for (const name of [
    "common", "quick", "heap", "merge/api",
    "simple/insertion", "simple/selection", "simple/exchange", "simple/gap",
]) {
    test(`vec/sort/${name} を単独で読み込める`, () => {
        const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "alloc/collections/vec/sort/${name}" as *
fn main %fn void i32 \void:
    0
`);
        assert.deepEqual(WebAssembly.Module.imports(module), []);
    });
}

#!/usr/bin/env node
// StdErrorKind の全組合せを、ホスト関数を渡さずに Wasm で比較する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

test("StdErrorKind の等値比較と不等比較が全組合せで一致する", () => {
    const root = path.resolve(__dirname, "..", "stdlib");
    const source = fs.readFileSync(path.join(root, "core/result.nepl"), "utf8").replace(/\r\n/g, "\n");
    const body = source.match(/^pub enum StdErrorKind:\n((?:    .*\n)+)/m)?.[1];
    assert.ok(body);
    const variants = body.trim().split(/\s+/);
    assert.ok(variants.length > 1);
    const arms = variants.map((name, i) => `        ${i}: StdErrorKind::${name}`).join("\n");
    const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/traits/eq" as *

fn variant %fn i32 StdErrorKind \index:
    match index:
${arms}
        _: StdErrorKind::Other

fn main %fn i32 fn i32 i32 \left\right:
    let a variant left
    let b variant right
    if (eq a b) (if (ne a b) -1 1) (if (ne a b) 0 -1)
`, loadStdlibVfsFromFs(root));
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const { main } = new WebAssembly.Instance(module, {}).exports;
    assert.equal(typeof main, "function");
    const compare = main as (a: number, b: number) => number;
    for (const [a, left] of variants.entries()) {
        for (const [b, right] of variants.entries()) {
            assert.equal(compare(a, b), Number(a === b), `${left} / ${right}`);
        }
    }
});

test("数値の演算と比較を同時に読み込んでも型ごとに一つの実装を選択する", () => {
    const root = path.resolve(__dirname, "..", "stdlib");
    const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/mem/raw" as raw
#import "core/result" as *
#import "core/str" as text
#import "core/traits/eq" as *

fn compare <.T: Eq> %fn .T fn .T bool \a\b:
    Eq::eq a b

fn main %fn bool fn i32 fn i64 fn u8 fn f32 fn f64 i32 \b\x\y\z\f\g:
    let integers and (compare x x) (and (compare y y) (compare z z))
    let floats and (compare f f) (compare g g)
    let scalars and (compare b b) (and (eq x x) (eq "あ" "あ"))
    let errors ne StdErrorKind::OutOfMemory StdErrorKind::Other
    if (and integers (and floats (and scalars errors))) 1 0
`, loadStdlibVfsFromFs(root));
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const { main } = new WebAssembly.Instance(module, {}).exports;
    assert.equal(typeof main, "function");
    const compare = main as (b: number, x: number, y: bigint, z: number, f: number, g: number) => number;
    assert.equal(compare(1, -12, 1n << 55n, 255, 1.5, -2.0), 1);
    assert.equal(compare(0, 0, 0n, 0, Number.NaN, 1), 0);
    assert.equal(compare(0, 0, 0n, 0, 1, Number.NaN), 0);
});

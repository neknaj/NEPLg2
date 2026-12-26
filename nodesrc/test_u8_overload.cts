#!/usr/bin/env node
// 同名の i32 演算を同時に読み込み、u8 の全入力で型の選択と演算結果を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

type Operation = (x: number, y: number) => number | boolean;
const operations: Record<string, Operation> = {
    add: (x, y) => (x + y) & 255,
    sub: (x, y) => (x - y) & 255,
    mul: (x, y) => (x * y) & 255,
    div_u: (x, y) => Math.floor(x / y),
    rem_u: (x, y) => x % y,
    eq: (x, y) => x === y,
    ne: (x, y) => x !== y,
    lt_u: (x, y) => x < y,
    le_u: (x, y) => x <= y,
    gt_u: (x, y) => x > y,
    ge_u: (x, y) => x >= y,
};

for (const [name, evaluate] of Object.entries(operations)) {
    test(`u8 の ${name} を全入力で照合する`, () => {
        const result = typeof evaluate(1, 1) === "boolean" ? "bool" : "u8";
        const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "core/math/i32" as *
#import "core/math/u8" as *
fn main %fn u8 fn u8 ${result} \x\y:
    x |> ${name} y
`);
        assert.deepEqual(WebAssembly.Module.imports(module), []);
        const main = new WebAssembly.Instance(module).exports.main as (x: number, y: number) => number;
        for (let x = 0; x <= 255; x++) {
            for (let y = 0; y <= 255; y++) {
                if (y === 0 && (name === "div_u" || name === "rem_u")) {
                    assert.throws(() => main(x, y), WebAssembly.RuntimeError);
                } else {
                    const expected = Number(evaluate(x, y));
                    const actual = main(x, y);
                    if (actual !== expected) assert.equal(actual, expected, `${name} ${x} ${y}`);
                }
            }
        }
    });
}

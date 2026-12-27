#!/usr/bin/env node
// 有限値の整数部は BigInt と照合する。書式化に必要な割り当ては返り値の領域 1 件に限る。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

function readString(memory: WebAssembly.Memory, address: number) {
    const bytes = new DataView(memory.buffer).getUint32(address, true);
    return Buffer.from(memory.buffer, address + 4, bytes).toString("utf8");
}

function formatter(type: string, checked: boolean) {
    const body = checked
        ? "match try_format x:\n        Result::Ok text: text\n        Result::Err error: std_error_kind_str error"
        : "format x";
    return compile(String.raw`#entry main
#target core
#import "core/result" as *
#import "alloc/string/float/format" as *
fn main %fn ${type} str \x:
    ${body}
`, allocatorFiles());
}

for (const type of ["f64", "f32"]) {
    test(`${type} の非有限値、符号付きゼロ、小数と整数の境界、出力の確保失敗`, () => {
        const checked = formatter(type, true);
        const fallback = formatter(type, false);
        const maximum = type === "f64" ? Number.MAX_VALUE : 2 ** 128 - 2 ** 104;
        const minimum = type === "f64" ? Number.MIN_VALUE : 2 ** -149;
        const lower = 2 ** 63 - (type === "f64" ? 1024 : 2 ** 39);
        const cases: [number, string][] = [
            [Infinity, "inf"], [-Infinity, "-inf"], [NaN, "nan"], [-NaN, "nan"],
            [0, "0"], [-0, "0"], [minimum, "0"], [-minimum, "-0"],
            [1 / 64, "0.015625"], [-2 / 3, "-0.666666"], [-10.5, "-10.5"],
            [1, "1"], [-1, "-1"], [lower, BigInt(lower).toString()],
            [2 ** 63, "9223372036854775808"], [-(2 ** 63), "-9223372036854775808"],
            [maximum, BigInt(maximum).toString()], [-maximum, BigInt(-maximum).toString()],
        ];
        for (const [x, expected] of cases) {
            for (const module of [checked, fallback]) {
                const result = observe(module, x);
                assert.equal(readString(result.memory, result.result), expected, String(x));
                if (x === 0 || !Number.isFinite(x)) {
                    assert.deepEqual(result.requests, []);
                    assert.equal(result.live.size, 0);
                    continue;
                }
                const size = result.requests[0];
                const exact = expected.length + 4;
                assert.ok(size === exact || (Math.abs(x) >= 2 ** 63 && size === exact + 1));
                assert.deepEqual(result.requests, [size]);
                assert.deepEqual([...result.live], [[result.result, size]]);
                const failed = observe(module, x, 1);
                assert.equal(readString(failed.memory, failed.result), module === checked ? "OutOfMemory" : "0");
                assert.deepEqual(failed.requests, [size]);
                assert.equal(failed.live.size, 0);
            }
        }
    });
}

test("2^63 以上の f64 の各指数で最小、最大、中間の仮数を十進整数と比較する", () => {
    const module = compile(String.raw`#entry main
#target core
#import "alloc/string/float/format" as *
fn main %fn f64 str \x:
    format x
`);
    const { main, memory } = new WebAssembly.Instance(module, {}).exports;
    assert.ok(memory instanceof WebAssembly.Memory && typeof main === "function");
    for (let exponent = 63; exponent <= 1023; exponent++) {
        const low = 1n << BigInt(exponent);
        const step = low >> 52n;
        const limit = 2n * low - step;
        const width = 1 + Math.trunc((exponent + 1) * 30103 / 100000);
        assert.ok(limit.toString().length <= width && width <= low.toString().length + 1);
        for (const value of [low, low + step, low + (low >> 1n), limit]) {
            const result = readString(memory, main(Number(value)));
            assert.equal(result, value.toString(), `exponent=${exponent}, value=${value}`);
        }
    }
});

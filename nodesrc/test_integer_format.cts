#!/usr/bin/env node
// 書式化前後の確保要求と、領域を確保できない場合の型付きエラーを検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

function output(run: ReturnType<typeof observe>) {
    const { result, memory } = run;
    const length = new DataView(memory.buffer).getUint32(result, true);
    return Buffer.from(memory.buffer, result + 4, length).toString("utf8");
}

test("符号付きと符号なしの整数は符号を含む長さで出力を 1 回だけ確保する", () => {
    const values: [string, bigint][] = [
        ["0", 0n],
        ["-2147483648", -(1n << 31n)],
        ["2147483647", (1n << 31n) - 1n],
        ["(%u8 cast 255)", 255n],
        ["minimum", -(1n << 63n)],
        ["maximum", (1n << 63n) - 1n],
        ["(i128 minimum zero)", -(1n << 127n)],
        ["(i128 maximum all)", (1n << 127n) - 1n],
        ["(u128 all all)", (1n << 128n) - 1n],
        ["(u128 one one)", (1n << 64n) + 1n],
    ];
    const radices = [2, 8, 10, 16, -2147483648, -1, 0, 1, 3, 17, 2147483647];
    const branches = radices.map((r, i) => `        ${i}: ${r}`).join("\n");
    const calls = values.map(([value], i) => `        ${i}: format_radix ${value} radix`).join("\n");
    const module = compile(String.raw`#entry main
#target core
#import "alloc/string/integer/format" as *
#import "core/result" as *
#import "core/math" as *
#import "core/cast" as *
fn selected %fn i32 str \mode:
    let zero %i64 cast 0
    let one %i64 cast 1
    let all %i64 cast -1
    let minimum shl one (%i64 cast 63)
    let maximum sub minimum one
    let radix match rem_s mode ${radices.length}:
${branches}
        _: 0
    let result match div_s mode ${radices.length}:
${calls}
        _: format_radix 0 radix
    match result:
        Result::Ok text: text
        Result::Err error:
            match error:
                IntegerFormatError::InvalidRadix r: if eq radix r "InvalidRadix" "wrong radix"
                IntegerFormatError::OutOfMemory: "OutOfMemory"
fn main %fn i32 str \mode:
    if eq mode -1:
        then: format -314
        else: selected mode
`, allocatorFiles());

    for (const [index, [, value]] of values.entries()) {
        for (const [k, radix] of radices.entries()) {
            const input = radices.length * index + k;
            const valid = [2, 8, 10, 16].includes(radix);
            const expected = valid ? value.toString(radix) : "InvalidRadix";
            const run = observe(module, input);
            assert.equal(output(run), expected, `value=${value}, radix=${radix}`);
            if (!valid || value === 0n) {
                assert.deepEqual(run.requests, []);
                assert.equal(run.live.size, 0);
                continue;
            }
            const size = expected.length + 4;
            assert.deepEqual(run.requests, [size]);
            assert.deepEqual([...run.live], [[run.result, size]]);
            const failed = observe(module, input, 1);
            assert.equal(output(failed), "OutOfMemory");
            assert.deepEqual(failed.requests, [size]);
            assert.equal(failed.live.size, 0);
        }
    }
    const fallback = observe(module, -1, 1);
    assert.equal(output(fallback), "0");
    assert.deepEqual(fallback.requests, [8]);
    assert.equal(fallback.live.size, 0);
});

#!/usr/bin/env node
// 128 ビット整数の桁ごとの乗除算を、整数の上下各 64 ビットと余りに分けて照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

test("各基数に対する u128 の商、余り、積をすべてのビット境界で検査する", () => {
    const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "core/cast" as *
#import "core/math/int128" as *
#import "core/math/i32" as *
#import "core/traits/copy/primitive" as *
#import "core/str/integer/common/u128" as *
fn main %fn i64 fn i64 fn i32 fn i32 i64 \hi\lo\radix\part:
    let value u128 hi lo
    if lt part 3:
        then:
            let qr u128_divrem_small value radix
            if eq part 2:
                then: cast qr.remainder
                else: if eq part 0 qr.quotient.hi qr.quotient.lo
        else:
            let product u128_mul_small value radix
            if eq part 3 product.hi product.lo
`);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const { main } = new WebAssembly.Instance(module, {}).exports;
    const run = main as (hi: bigint, lo: bigint, radix: number, part: number) => bigint;
    const values = new Set([0n, 0x1234_5678_9abc_def0_fedc_ba98_7654_3210n]);
    for (let bit = 0n; bit < 128n; bit++) {
        for (const delta of [-1n, 0n, 1n]) values.add((1n << bit) + delta);
    }
    values.add((1n << 128n) - 1n);
    for (const n of values) {
        for (const radix of [2, 8, 10, 16]) {
            const base = BigInt(radix);
            const high = n >> 64n;
            const low = BigInt.asUintN(64, n);
            const quotient = n / base;
            const product = n * base;
            const words = [quotient >> 64n, quotient, n % base, product >> 64n, product];
            for (const [part, word] of words.entries()) {
                const actual = run(high, low, radix, part);
                assert.equal(actual, BigInt.asIntN(64, word), `n=${n}, radix=${radix}, part=${part}`);
            }
        }
    }
});

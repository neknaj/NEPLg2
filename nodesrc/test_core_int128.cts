#!/usr/bin/env node
// 64 ビットの部分積と 128 ビットの積を、桁数に制限のない整数の演算と照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

test("mul_wide と i128 の mul は 32 ビット境界と桁上がりを含む積の上下各 64 ビットを返す", () => {
    const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "core/math/int128" as *
#import "core/math/i32" as *
#import "core/traits/copy/primitive" as *

fn main %fn i64 fn i64 fn i64 fn i64 fn i32 i64 \ah\al\bh\bl\part:
    if lt part 2:
        then:
            let product mul_wide al bl
            if eq part 0 product.lo product.hi
        else:
            let product mul (i128 ah al) (i128 bh bl)
            if eq part 2 product.lo product.hi
`);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const { main } = new WebAssembly.Instance(module, {}).exports;
    const run = main as (ah: bigint, al: bigint, bh: bigint, bl: bigint, part: number) => bigint;
    const values = [
        0n, 1n, 2n, 0x7fff_ffffn, 0x8000_0000n, 0xffff_ffffn, 0x1_0000_0000n,
        0x1_0000_0001n, 0x7fff_ffff_ffff_ffffn, 0x8000_0000_0000_0000n, 0xffff_ffff_ffff_fffen,
        0xffff_ffff_ffff_ffffn, -1n, -2n, 1n << 64n, 1n << 127n, (1n << 127n) - 1n,
        0x0123_4567_89ab_cdef_fedc_ba98_7654_3210n,
    ];
    for (const a of values) {
        for (const b of values) {
            const al = BigInt.asUintN(64, a);
            const bl = BigInt.asUintN(64, b);
            for (const part of [0, 1, 2, 3]) {
                const product = part < 2 ? al * bl : a * b;
                const expected = BigInt.asIntN(64, (part & 1) === 0 ? product : product >> 64n);
                assert.equal(run(a >> 64n, al, b >> 64n, bl, part), expected, `${a} * ${b}, part ${part}`);
            }
        }
    }
});

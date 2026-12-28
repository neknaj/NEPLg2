#!/usr/bin/env node
// 引数を Wasm に渡し、符号付き整数の和、差、積を任意精度整数の演算と照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

const operations = ["add", "sub", "mul"];
for (const bits of [32, 64]) {
    test(`i${bits} の通常演算、checked、saturating の境界と戻り値`, () => {
        const type = "i" + bits;
        const branches = operations.map((op, i) => `        ${3 * i}: wrapping::${op} a b
        ${3 * i + 1}: saturating::${op} a b
        ${3 * i + 2}:
            let result %Option ${type} checked::${op} a b
            match result:
                Option::Some value: value
                Option::None: fallback`).join("\n");
        const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "core/option" as *
#import "core/math/${type}/arith" as wrapping
#import "core/math/checked" as checked
#import "core/math/saturating" as saturating

fn main %fn ${type} fn ${type} fn i32 fn ${type} ${type} \a\b\mode\fallback:
    match mode:
${branches}
        _:
            #intrinsic "unreachable"
`);
        assert.deepEqual(WebAssembly.Module.imports(module), []);
        const { main } = new WebAssembly.Instance(module).exports;
        assert.ok(typeof main === "function");
        assert.equal(main.length, 4);

        const min = -(1n << BigInt(bits - 1));
        const max = -min - 1n;
        const word = (n: bigint) => bits === 64 ? n : Number(n);
        function check(a: bigint, b: bigint) {
            for (const [i, exact] of [a + b, a - b, a * b].entries()) {
                const label = `${type} ${operations[i]} ${a} ${b}`;
                const run = (mode: number, fallback = 0n) => main(word(a), word(b), 3 * i + mode, word(fallback));
                assert.equal(run(0), word(BigInt.asIntN(bits, exact)), "wrapping " + label);
                assert.equal(run(1), word(exact < min ? min : exact > max ? max : exact), "saturating " + label);
                // 代替値を変え、Some 0 と Some 1 も None から区別する。
                for (const fallback of [0n, 1n]) {
                    const expected = exact < min || exact > max ? fallback : exact;
                    assert.equal(run(2, fallback), word(expected), `checked ${label}, fallback=${fallback}`);
                }
            }
        }

        // 平方や 2 倍の値が表現範囲を超える境界の前後を、両方の引数順で検査する。
        const root = bits === 32 ? 46_340n : 3_037_000_499n;
        const edges = [
            min, min + 1n, min / 2n - 1n, min / 2n, -root - 1n, -root, -2n, -1n, 0n,
            1n, 2n, root, root + 1n, max / 2n, max / 2n + 1n, max - 1n, max,
        ];
        if (bits === 64) edges.push((1n << 53n) + 1n, -(1n << 53n) - 1n);
        for (const a of edges) for (const b of edges) check(a, b);

        // 固定した種から全幅と半幅の組を作り、積が範囲内に収まる場合も検査する。
        let seed = 127n;
        function next() {
            seed = BigInt.asUintN(64, seed * 6364136223846793005n + 1442695040888963407n);
            return BigInt.asIntN(bits, seed);
        }
        const shift = BigInt(bits / 2);
        for (let i = 0; i < 24; ++i) {
            const a = next(), b = next();
            check(a, b);
            check(a >> shift, b >> shift);
        }
    });
}

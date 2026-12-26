#!/usr/bin/env node
// 十進表記の丸め境界を整数で計算し、入力と隣接する浮動小数点数のビット列を Wasm で照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { readFileSync }: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

test("丸め境界の計算に用いる 2 と 5 のべきは多倍長整数の値に一致する", () => {
    const file = path.join(__dirname, "../stdlib/alloc/string/float/round.nepl");
    const source = readFileSync(file, "utf8").replaceAll("\r\n", "\n");
    for (const [base, stride, count] of [[2, 32, 9], [2, 320, 3], [5, 16, 13], [5, 224, 4]]) {
        const prefix = "fn power_" + base + "_" + stride + " ";
        const start = source.indexOf(prefix);
        assert.notEqual(start, -1, prefix);
        const table = source.slice(start, source.indexOf("\n\n", start));
        const entries = [...table.matchAll(/^\s*(\d+|_): "(\d+)"$/gm)];
        assert.equal(entries.length, count + 1, prefix);
        for (let i = 1; i <= count; ++i) {
            assert.equal(entries[i - 1][1], String(i));
            assert.equal(entries[i - 1][2], String(BigInt(base) ** BigInt(stride * i)));
        }
        assert.deepEqual(entries[count].slice(1), ["_", "1"]);
    }
});

type Sample = { text: string, expected: bigint | null };

function samples(bits: 32 | 64): Sample[] {
    const width = bits === 32 ? 23n : 52n;
    const bias = bits === 32 ? 127n : 1023n;
    const normal = 1n << width;
    const one = bias << width;
    const infinity = (2n * bias + 1n) << width;
    const sign = 1n << BigInt(bits - 1);
    const cases: Sample[] = [
        { text: "0", expected: 0n },
        { text: "-0", expected: sign },
        { text: "-0.0e+99999999999", expected: sign },
        { text: "1e4294967296", expected: infinity },
        { text: "-1e4294967296", expected: sign | infinity },
        { text: "1e-4294967296", expected: 0n },
        { text: "-1e-4294967296", expected: sign },
        { text: "1" + "0".repeat(400) + "e-400", expected: one },
        { text: "+0." + "0".repeat(400) + "1e401", expected: one },
        { text: ".5", expected: one - normal },
        { text: "1.", expected: one },
        { text: "1.25000", expected: one + (normal >> 2n) },
    ];
    for (const text of ["", ".", "+", "-", "e2", "1e+", "1e-", "1e4294967296x", "1.2.3", "2あ", "nan", "-inf"]) {
        cases.push({ text, expected: null });
    }
    // 隣接する正数の中点を分母が 2 のべきである分数として求め、有限十進小数に変換する。
    // 中点の最終桁より 1 桁小さい値を加減し、最近接偶数丸めと二重丸めを区別する。
    for (const lower of [0n, 1n, normal - 1n, normal, one - 1n, one, one + 1n, infinity - 2n, infinity - 1n]) {
        const exponent = lower >> width;
        const mantissa = exponent === 0n ? lower : normal + lower % normal;
        const power = (exponent || 1n) - bias - width - 1n;
        const twice = 2n * mantissa + 1n;
        const unscaled = power < 0n ? twice * 5n ** -power : twice << power;
        const decimalPlaces = (power < 0n ? -power : 0n) + 1n;
        for (const delta of [-1n, 0n, 1n]) {
            const text = String(unscaled * 10n + delta) + "e-" + decimalPlaces;
            const upper = delta === 1n || (delta === 0n && (lower & 1n) === 1n);
            const expected = upper ? lower + 1n : lower;
            cases.push({ text, expected }, { text: "-" + text, expected: sign | expected });
        }
    }
    return cases;
}

for (const bits of [32, 64] as const) {
    test("f" + bits + " のゼロ、非正規化数、正規化数、無限大の境界を検査する", () => {
        const cases = samples(bits);
        const literals = cases.map(({ text }, i) => "        " + i + ": " + JSON.stringify(text)).join("\n");
        const type = "f" + bits;
        const source = [
            "#entry main",
            "#target core",
            "#indent 4",
            '#import "core/math" as *',
            '#import "core/result" as *',
            '#import "core/cast" as *',
            '#import "alloc/string/float/parse" as *',
            "fn main %fn i32 " + type + " \\index:",
            "    let text match index:",
            literals,
            '        _: ""',
            "    match to_" + type + " text:",
            "        Result::Ok value: value",
            "        Result::Err _: div (%" + type + " cast 0) (%" + type + " cast 0)",
            "",
        ].join("\n");
        const module = compile(source);
        assert.deepEqual(WebAssembly.Module.imports(module), []);
        const { main } = new WebAssembly.Instance(module).exports;
        const asBits = new DataView(new ArrayBuffer(8));
        for (const [index, { text, expected }] of cases.entries()) {
            const result = (main as (n: number) => number)(index);
            if (expected === null) {
                assert.ok(Number.isNaN(result), text);
            } else if (bits === 32) {
                asBits.setFloat32(0, result);
                assert.equal(BigInt(asBits.getUint32(0)), expected, text);
            } else {
                asBits.setFloat64(0, result);
                assert.equal(asBits.getBigUint64(0), expected, text);
            }
        }
    });
}

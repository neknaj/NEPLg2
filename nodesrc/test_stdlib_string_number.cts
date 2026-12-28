#!/usr/bin/env node
// 十進表記の丸め境界を整数で計算し、入力と隣接する浮動小数点数のビット列を Wasm で照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { readFileSync }: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

const files = Object.fromEntries(
    ["number.nepl", "float/parse.nepl", "float/round.nepl"].map(name => [
        "/stdlib/core/str/" + name, readFileSync(path.join(__dirname, "../stdlib/core/str", name), "utf8"),
    ]),
);

test("丸め境界の計算に用いる 2 と 5 のべきは多倍長整数の値に一致する", () => {
    const source = files["/stdlib/core/str/float/round.nepl"].replaceAll("\r\n", "\n");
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

type Failure =
    | ["InvalidRange" | "EmptyInput" | "SignWithoutDigits" | "MissingMantissaDigits" | "MissingExponentDigits" | "UnsupportedSymbol"]
    | ["InvalidCharacter" | "InvalidExponentDigit", number, number];
type Sample = { text: string, expected: bigint | Failure };

function samples(bits: 32 | 64): Sample[] {
    const width = bits === 32 ? 23n : 52n;
    const bias = bits === 32 ? 127n : 1023n;
    const normal = 1n << width;
    const one = bias << width;
    const infinity = (2n * bias + 1n) << width;
    const sign = 1n << BigInt(bits - 1);
    const cases: Sample[] = [
        { text: "0", expected: 0n },
        { text: "+1", expected: one },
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
    const failures: [string, Failure][] = [
        ["", ["EmptyInput"]],
        ["+", ["SignWithoutDigits"]], ["-", ["SignWithoutDigits"]],
        [".", ["MissingMantissaDigits"]], ["-.", ["MissingMantissaDigits"]], ["e2", ["MissingMantissaDigits"]],
        ["1e", ["MissingExponentDigits"]], ["1e+", ["MissingExponentDigits"]], ["1e-", ["MissingExponentDigits"]],
        ["1.2.3", ["InvalidCharacter", 3, 4]], ["1 ", ["InvalidCharacter", 1, 2]],
        ["2é", ["InvalidCharacter", 1, 3]], ["2あ", ["InvalidCharacter", 1, 4]],
        ["-2𠮷", ["InvalidCharacter", 2, 6]], ["--1", ["InvalidCharacter", 1, 2]],
        ["1ex", ["InvalidExponentDigit", 2, 3]], ["1e2 ", ["InvalidExponentDigit", 3, 4]],
        ["1e4294967296x", ["InvalidExponentDigit", 12, 13]], ["1e一", ["InvalidExponentDigit", 2, 5]],
        ["-1E+𠮷", ["InvalidExponentDigit", 4, 8]],
    ];
    for (const [text, expected] of failures) cases.push({ text, expected });
    for (const text of ["nan", "inf", "+nan", "-nan", "+inf", "-inf"]) {
        cases.push({ text, expected: ["UnsupportedSymbol"] });
    }
    for (const text of ["NaN", "Infinity", "info", "nanx"]) {
        cases.push({ text, expected: ["InvalidCharacter", 0, 1] });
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

// Wasm 境界では結果のビット列とエラーの各フィールドを個別に取得する。
const kinds = ["ok", "InvalidRange", "EmptyInput", "SignWithoutDigits", "MissingMantissaDigits",
    "MissingExponentDigits", "UnsupportedSymbol", "InvalidCharacter", "InvalidExponentDigit"];
const describeError = String.raw`
fn detail %fn i32 fn FloatParseSpan fn i32 i32 \kind\span\part:
    match part:
        0: kind
        1: span.start
        _: span.end

fn error_code %fn FloatParseError fn i32 i32 \error\part:
    match error:
        FloatParseError::InvalidRange: 1
        FloatParseError::EmptyInput: 2
        FloatParseError::SignWithoutDigits: 3
        FloatParseError::MissingMantissaDigits: 4
        FloatParseError::MissingExponentDigits: 5
        FloatParseError::UnsupportedSymbol: 6
        FloatParseError::InvalidCharacter span: detail 7 span part
        FloatParseError::InvalidExponentDigit span: detail 8 span part
`;

for (const bits of [32, 64] as const) {
    test("f" + bits + " の丸め境界、エラーの種類、UTF-8 の位置を文字列全体と区間で照合する", () => {
        const cases = samples(bits);
        const strings = cases.flatMap(({ text }) => [text, "前" + text + "後"]);
        const literals = strings.map((text, i) => "        " + i + ": " + JSON.stringify(text)).join("\n");
        const type = "f" + bits;
        const source = String.raw`#entry main
#target core
#indent 4
#import "core/math" as *
#import "core/result" as *
#import "core/cast" as *
#import "core/str/number" as *
#import "core/str/float/parse" as *
${describeError}

fn main %fn i32 fn i32 fn i32 fn i32 fn bool fn i32 ${type} \index\mode\start\end\negative\part:
    let text match index:
${literals}
        _: ""
    let digits NumberText text start end negative
    let parsed %Result ${type} FloatParseError match mode:
        0: parse text
        1:
            let read %fn str Result ${type} FloatParseError parse
            read text
        2: parse digits
        3:
            let read %fn NumberText Result ${type} FloatParseError parse
            read digits
        _:
            #intrinsic "unreachable"
    match parsed:
        Result::Ok value: if eq part -1 value %${type} cast 0
        Result::Err error:
            if eq part -1:
                then:
                    let zero %${type} cast 0
                    div zero zero
                else: %${type} cast error_code error part
`;
        const module = compile(source, files);
        assert.deepEqual(WebAssembly.Module.imports(module), []);
        const { main } = new WebAssembly.Instance(module).exports;
        assert.ok(typeof main === "function");
        const run = main as (...args: number[]) => number;
        const asBits = new DataView(new ArrayBuffer(8));
        function compare(index: number, mode: number, start: number, end: number, negative: boolean, expected: bigint | Failure) {
            const read = (part: number) => run(index, mode, start, end, Number(negative), part);
            const label = JSON.stringify({ text: strings[index], mode, start, end, negative });
            if (typeof expected === "bigint") {
                if (bits === 32) {
                    asBits.setFloat32(0, read(-1));
                    assert.equal(BigInt(asBits.getUint32(0)), expected, label);
                } else {
                    asBits.setFloat64(0, read(-1));
                    assert.equal(asBits.getBigUint64(0), expected, label);
                }
                return;
            }
            assert.equal(kinds[read(0)], expected[0], label);
            if (expected.length === 3) assert.deepEqual([read(1), read(2)], expected.slice(1), label);
        }
        for (const [index, { text, expected }] of cases.entries()) {
            const end = Buffer.byteLength(text);
            for (const mode of [0, 1]) compare(2 * index, mode, 0, end, false, expected);
            // 区間の先頭では符号を除外し、診断位置は元の文字列の先頭から数える。
            const offset = Buffer.byteLength("前");
            const start = offset + Number(/^[+-]/.test(text));
            let shifted = expected;
            if (typeof expected !== "bigint" && expected.length === 3) {
                shifted = [expected[0], expected[1] + offset, expected[2] + offset];
            }
            if (text === "+") shifted = ["EmptyInput"];
            for (const mode of [2, 3]) compare(2 * index + 1, mode, start, end + offset, text.startsWith("-"), shifted);
        }
        for (const mode of [2, 3]) {
            for (const [start, end] of [[-1, 4], [4, 3], [1, 4], [3, 5], [1, 1], [3, 2147483647]]) {
                compare(strings.indexOf("前0後"), mode, start, end, true, ["InvalidRange"]);
            }
            compare(strings.indexOf("前+1後"), mode, 3, 5, false, ["InvalidCharacter", 3, 4]);
            compare(strings.indexOf("前-0後"), mode, 3, 5, true, ["InvalidCharacter", 3, 4]);
        }
    });
}

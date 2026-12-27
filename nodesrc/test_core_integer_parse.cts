#!/usr/bin/env node
// 受理する整数範囲と、範囲外・不正な桁・不正な区間を 5 型で照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

type Sample = {
    source: string, radix: number, negative: boolean, start: number, end: number, expected: bigint[],
};

function samples(type: string) {
    const cases: Sample[] = [];
    const signed = type[0] === "i";
    const width = BigInt(type.slice(1));
    const limit = 1n << (signed ? width - 1n : width);
    function add(body: string, radix: number, negative: boolean, expected: bigint[], start = 3, end = 3 + Buffer.byteLength(body)) {
        cases.push({ source: "前" + body + "後", start, end, radix, negative, expected });
    }
    for (const radix of [2, 8, 10, 16]) {
        for (const n of [0n, 1n, limit / 2n, limit - 1n, limit, limit + 1n, 1n << 128n]) {
            const text = "00" + n.toString(radix).toUpperCase();
            for (const negative of [false, true]) {
                if (negative && !signed) {
                    add(text, radix, true, [9n]);
                } else if (negative ? n > limit : n >= limit) {
                    add(text, radix, negative, [negative ? 8n : 7n]);
                } else {
                    const value = negative ? -n : n;
                    const expected = [0n, BigInt.asIntN(64, value)];
                    if (width === 128n) expected.push(BigInt.asIntN(64, value >> 64n));
                    add(text, radix, negative, expected);
                }
            }
        }
        add("1雪", radix, false, [6n, BigInt(radix), 4n, 7n]);
        add("1🙂", radix, false, [6n, BigInt(radix), 4n, 8n]);
        add("0x1", radix, false, [5n, BigInt(radix), 4n, 5n]);
        add("", radix, false, [3n]);
        add("", radix, true, [4n]);
        add("1", radix, false, [2n], 1, 4);
        add("1", radix, false, [2n], 3, 5);
        add("1", radix, false, [2n], 4, 3);
        add("1", radix, false, [2n], -1, 3);
        add("1", radix, false, [2n], 3, 2147483647);
    }
    for (const radix of [-2147483648, -1, 0, 1, 3, 17, 2147483647]) {
        add("1", radix, false, [1n, BigInt(radix)], -1, 4);
    }
    return cases;
}

for (const type of ["u8", "i32", "i64", "u128", "i128"]) {
    test(type + " の基数、正負の境界、元の UTF-8 バイト区間を検査する", () => {
        const cases = samples(type);
        const strings = [...new Set(cases.map(t => t.source))];
        const literals = strings.map((src, index) => "        " + index + ": " + JSON.stringify(src)).join("\n");
        const word = type.endsWith("128") ? "if eq part 1 value.lo value.hi"
            : type === "i64" ? "value"
            : type === "i32" ? "%i64 cast value"
            : "%i64 cast (%i32 cast value)";
        const source = String.raw`#entry main
#target core
#import "core/str/number" as *
#import "core/str/integer/parse" as *
#import "core/math" as *
#import "core/result" as *
#import "core/cast" as *

fn detail %fn i32 fn IntegerDigit fn i32 i32 \kind\digit\part:
    match part:
        0: kind
        1: digit.radix
        2: digit.start
        _: digit.end

fn error_code %fn IntegerParseError fn i32 i32 \error\part:
    match error:
        IntegerParseError::InvalidRadix value: if eq part 0 1 value
        IntegerParseError::InvalidRange: 2
        IntegerParseError::EmptyInput: 3
        IntegerParseError::SignWithoutDigits: 4
        IntegerParseError::UnexpectedPrefix digit: detail 5 digit part
        IntegerParseError::InvalidDigit digit: detail 6 digit part
        IntegerParseError::PositiveOverflow: 7
        IntegerParseError::NegativeOverflow: 8
        IntegerParseError::NegativeUnsigned: 9

fn main %fn i32 fn i32 fn bool fn i32 fn i32 fn i32 i64 \index\radix\negative\start\end\part:
    let source match index:
${literals}
        _: ""
    let parsed %Result ${type} IntegerParseError parse radix (NumberText source start end negative)
    match parsed:
        Result::Ok value:
            if eq part 0:
                then: %i64 cast 0
                else: ${word}
        Result::Err error: %i64 cast (error_code error part)
`;
        const module = compile(source);
        assert.deepEqual(WebAssembly.Module.imports(module), []);
        const { main } = new WebAssembly.Instance(module).exports;
        assert.ok(typeof main === "function");
        for (const { source, radix, negative, start, end, expected } of cases) {
            for (const [part, value] of expected.entries()) {
                const result: bigint = main(strings.indexOf(source), radix, Number(negative), start, end, part);
                assert.equal(result, value, JSON.stringify({ source, radix, negative, start, end, part }));
            }
        }
    });
}

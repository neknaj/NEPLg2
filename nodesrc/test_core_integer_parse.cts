#!/usr/bin/env node
// 受理する整数範囲と、範囲外・不正な桁・不正な区間を 5 型で照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { readFileSync }: typeof import("node:fs") = require("node:fs");
const { resolve }: typeof import("node:path") = require("node:path");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

const files = Object.fromEntries(
    ["stdlib/core/str/integer/parse.nepl", "stdlib/core/str/number.nepl"].map(
        file => ["/" + file, readFileSync(resolve(__dirname, "..", file), "utf8")],
    ),
);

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
        add("1雪", radix, true, signed ? [6n, BigInt(radix), 4n, 7n] : [9n]);
        add("1🙂", radix, false, [6n, BigInt(radix), 4n, 8n]);
        add("0x1", radix, false, [5n, BigInt(radix), 4n, 5n]);
        add("0x1", radix, true, signed ? [5n, BigInt(radix), 4n, 5n] : [9n]);
        add("", radix, false, [3n]);
        add("", radix, true, [4n]);
        for (const sign of ["+", "-"]) {
            add(sign, radix, false, [4n]);
            add(sign, radix, true, signed ? [6n, BigInt(radix), 3n, 4n] : [9n]);
        }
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

// 検査用の Wasm 境界では列挙子と各フィールドを個別に読み出す。
const describeError = String.raw`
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
`;

function wholeSamples(cases: Sample[], signed: boolean) {
    const whole: Sample[] = [];
    function add(source: string, radix: number, expected: bigint[]) {
        whole.push({ source, radix, negative: false, start: 0, end: Buffer.byteLength(source), expected });
    }
    for (const t of cases) {
        if (t.start !== 3 || t.end !== Buffer.byteLength(t.source) - 3) continue;
        // 前後の文字を除去し、負号を含む入力の先頭に位置の基準を移す。
        const sign = t.negative ? "-" : "";
        const shift = BigInt(sign.length - t.start);
        const [kind, radix, start, end] = t.expected;
        const expected = kind === 5n || kind === 6n ? [kind, radix, start + shift, end + shift] : t.expected;
        add(sign + t.source.slice(1, -1), t.radix, expected);
    }
    for (const radix of [-2147483648, -1, 0, 1, 3, 17, 2147483647]) add("1", radix, [1n, BigInt(radix)]);
    add("+1", 10, [6n, 10n, 0n, 1n]);
    add(" 1", 10, [6n, 10n, 0n, 1n]);
    add("1 ", 10, [6n, 10n, 1n, 2n]);
    add("--1", 10, signed ? [6n, 10n, 1n, 2n] : [9n]);
    return whole;
}

for (const type of ["u8", "i32", "i64", "u128", "i128"]) {
    test(type + " の直接呼び出しと関数値で基数、整数の境界、UTF-8 の診断位置を照合する", () => {
        const cases = samples(type);
        const whole = wholeSamples(cases, type.startsWith("i"));
        const strings = [...new Set([...cases, ...whole].map(t => t.source))];
        const literals = strings.map((src, index) => "        " + index + ": " + JSON.stringify(src)).join("\n");
        const word = type.endsWith("128") ? "if eq part 1 value.lo value.hi"
            : type === "i64" ? "value"
            : type === "i32" ? "%i64 cast value"
            : "%i64 cast %i32 cast value";
        const source = String.raw`#entry main
#target core
#import "core/str/number" as *
#import "core/str/integer/parse" as *
#import "core/math" as *
#import "core/result" as *
#import "core/cast" as *
${describeError}

fn main %fn i32 fn i32 fn bool fn i32 fn i32 fn i32 fn i32 i64 \index\radix\negative\start\end\part\mode:
    let source match index:
${literals}
        _: ""
    let digits NumberText source start end negative
    let parsed %Result ${type} IntegerParseError match mode:
        0: parse radix digits
        1: parse digits
        2:
            let read %fn i32 fn NumberText Result ${type} IntegerParseError parse
            read radix digits
        3:
            let read %fn NumberText Result ${type} IntegerParseError parse
            read digits
        4: parse radix source
        5: parse source
        6:
            let read %fn i32 fn str Result ${type} IntegerParseError parse
            read radix source
        7:
            let read %fn str Result ${type} IntegerParseError parse
            read source
        8: parse radix number_text source start end
        9: parse number_text source start end
        _:
            #intrinsic "unreachable"
    match parsed:
        Result::Ok value:
            if eq part 0:
                then: %i64 cast 0
                else: ${word}
        Result::Err error: %i64 cast error_code error part
`;
        const module = compile(source, files);
        assert.deepEqual(WebAssembly.Module.imports(module), []);
        const { main } = new WebAssembly.Instance(module).exports;
        assert.ok(typeof main === "function");
        // 偶数は基数を明記し、直後の奇数は十進の省略形を使う。
        for (const group of [cases, whole]) {
            for (const { source, radix, negative, start, end, expected } of group) {
                const modes = group === cases ? [0, 2] : [4, 6, 8];
                if (radix === 10) modes.push(...modes.map(mode => mode + 1));
                for (const mode of modes) {
                    for (const [part, value] of expected.entries()) {
                        const result: bigint = main(strings.indexOf(source), radix, Number(negative), start, end, part, mode);
                        assert.equal(result, value, JSON.stringify({ source, radix, negative, start, end, mode, part }));
                    }
                }
            }
        }
    });
}

test("負号を含む区間で空入力と UTF-8 の境界の誤りを区別する", () => {
    const text = "前-07後";
    const source = String.raw`#entry main
#target core
#no_prelude
#import "core/str/number" as *
#import "core/str/integer/parse" as *
#import "core/math/i32" as *
#import "core/result" as *
${describeError}

fn main %fn i32 fn i32 fn i32 fn i32 i32 \start\end\mode\part:
    let text "${text}"
    let parsed %Result i32 IntegerParseError match mode:
        0: parse number_text text start end
        1: parse 10 number_text text start end
        2:
            let read %fn NumberText Result i32 IntegerParseError parse
            read number_text text start end
        _:
            let read %fn i32 fn NumberText Result i32 IntegerParseError parse
            read 10 number_text text start end
    match parsed:
        Result::Ok value: if eq part 0 0 value
        Result::Err error: error_code error part
`;
    const module = compile(source, files);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const { main } = new WebAssembly.Instance(module).exports;
    assert.ok(typeof main === "function");
    const bytes = Buffer.from(text);
    const offsets = [-2147483648, -1, ...Array.from({ length: bytes.length + 2 }, (_, i) => i), 2147483647];
    const boundary = new Set([0, 3, 4, 5, 6, 9]);
    for (const start of offsets) {
        for (const end of offsets) {
            const valid = start <= end && boundary.has(start) && boundary.has(end);
            const body = valid ? bytes.subarray(start, end).toString("utf8") : "";
            const sign = Number(body.startsWith("-"));
            const bad = /[^0-9]/u.exec(body.slice(sign));
            let expected: number[];
            if (!valid) expected = [2];
            else if (!body) expected = [3];
            else if (body === "-") expected = [4];
            else if (bad) {
                // 最初の不正な文字より前にある負号と数字は全て ASCII である。
                const position = start + sign + bad.index;
                expected = [6, 10, position, position + Buffer.byteLength(bad[0])];
            } else expected = [0, Number(body) || 0];
            for (const mode of [0, 1, 2, 3]) {
                for (const [part, value] of expected.entries()) {
                    assert.equal(main(start, end, mode, part), value, JSON.stringify({ start, end, body, mode, part }));
                }
            }
        }
    }
});

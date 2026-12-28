#!/usr/bin/env node
// 同じスコープの変換関数を期待型だけで選択し、生成した Wasm の値とエラー種別を照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

type Example = { label: string, lines: string[] };
const examples: Example[] = [];

function example(label: string, ...lines: string[]) {
    examples.push({ label, lines });
}

// 16777217 は f32 では 16777216 に丸められ、f64 では正確に表現できる。
// 128 ビット整数は上位と下位の両方を比較し、64 ビットへの切り詰めを検出する。
const unsignedLimit = 1n << 128n;
for (const [type, error, text, expected] of [
    ["bool", "BoolParseError", "true", "value"],
    ["bool", "BoolParseError", "false", "not value"],
    ["u8", "IntegerParseError", "255", "eq %i32 cast value 255"],
    ["i32", "IntegerParseError", "-17", "eq value -17"],
    ["i64", "IntegerParseError", "2147483648", "eq value add %i64 cast 2147483647 %i64 cast 1"],
    ["u128", "IntegerParseError", (unsignedLimit - 2n).toString(), "and eq value.hi %i64 cast -1 eq value.lo %i64 cast -2"],
    ["i128", "IntegerParseError", "-18446744073709551615", "and eq value.hi %i64 cast -1 eq value.lo %i64 cast 1"],
    ["f32", "FloatParseError", "16777217", "eq value %f32 cast 16777216"],
    ["f64", "FloatParseError", "16777217", "eq value %f64 cast 16777217"],
]) {
    for (const [name, failure] of [["parse", error], ["deserialize", "StdErrorKind"]]) {
        const result = `Result ${type} ${failure}`;
        const input = JSON.stringify(text);
        const label = `${type} への ${name} ${input}`;
        const check = `if ${expected} 1 0`;
        example(label + " に unwrap_ok の期待型を伝播する",
            `let value %${type} unwrap_ok ${name} ${input}`,
            check);
        example(label + " をパイプの結果型から選択する",
            `let parsed %${result}:`,
            `    ${input}`,
            `    |> ${name}`,
            "let value unwrap_ok parsed",
            check);
        example(label + " を関数値の型から選択する",
            `let read %fn str ${result} ${name}`,
            `let value unwrap_ok read ${input}`,
            check);
    }
}

// parse は個別の原因と位置を返し、deserialize は失敗を StdErrorKind::ParseError に集約する。
function failure(type: string, text: string, error: string, variant: string, condition = "true") {
    const input = JSON.stringify(text).replaceAll("\\u0000", "\\x00");
    example(`${type} の ${input} で ${error}::${variant} と ParseError を照合する`,
        `let standard match unwrap_err %Result ${type} StdErrorKind deserialize ${input}:`,
        "    StdErrorKind::ParseError: true",
        "    _: false",
        `match unwrap_err %Result ${type} ${error} parse ${input}:`,
        `    ${error}::${variant}: if and standard ${condition} 1 0`,
        "    _: 0");
}

failure("bool", "", "BoolParseError", "EmptyInput");
for (const text of ["0", "1", "TRUE", "False", " true", "false ", "true\0", "tru", "falsex", "真", "t雪", "🙂"]) {
    failure("bool", text, "BoolParseError", "InvalidLiteral");
}
failure("i32", "", "IntegerParseError", "EmptyInput");
failure("i32", "2147483648", "IntegerParseError", "PositiveOverflow");
failure("u8", "256", "IntegerParseError", "PositiveOverflow");
failure("u128", unsignedLimit.toString(), "IntegerParseError", "PositiveOverflow");
failure("i128", (1n << 127n).toString(), "IntegerParseError", "PositiveOverflow");
failure("i64", "1雪", "IntegerParseError", "InvalidDigit digit",
    "and eq digit.radix 10 and eq digit.start 1 eq digit.end 4");
failure("f32", "", "FloatParseError", "EmptyInput");
failure("f32", "1雪", "FloatParseError", "InvalidCharacter span", "and eq span.start 1 eq span.end 4");
failure("f64", "1e🙂", "FloatParseError", "InvalidExponentDigit span", "and eq span.start 2 eq span.end 6");
failure("f64", "1e+", "FloatParseError", "MissingExponentDigits");
failure("f64", "nan", "FloatParseError", "UnsupportedSymbol");

example("u8 の parse は負号を拒否し、deserialize は負のゼロを 0 として受理する",
    'let value %u8 unwrap_ok deserialize "-0"',
    'match unwrap_err %Result u8 IntegerParseError parse "-0":',
    "    IntegerParseError::NegativeUnsigned: if eq %i32 cast value 0 1 0",
    "    _: 0");

// 全例を一つのモジュールにまとめ、同じ名前と異なる結果型を持つ関数値を共存させる。
test("core の parse と deserialize はホスト関数を使用せず期待型から変換先を決定する", async t => {
    const branches = examples.map(({ lines }, index) =>
        `        ${index}:\n` + lines.map(line => "            " + line).join("\n"));
    const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/math" as *
#import "core/cast" as *
#import "core/str/integer/common/bool" as *
#import "core/str/integer/parse" as *
#import "core/str/float/parse" as *
#import "core/traits/deserialize" as *

fn main %fn i32 i32 \index:
    match index:
${branches.join("\n")}
        _: 0
`);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const { main } = new WebAssembly.Instance(module).exports;
    assert.ok(typeof main === "function");
    for (const [index, { label }] of examples.entries()) {
        await t.test(label, () => assert.equal(main(index), 1));
    }
});

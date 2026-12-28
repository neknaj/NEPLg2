#!/usr/bin/env node
// NEPL の文字列操作を実際の Wasm で実行し、UTF-8 のバイト列に対する結果と照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

function run(body: string): number {
    const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "core/str" as *
#import "core/math" as *
#import "core/traits/copy" as *
#import "core/traits/eq" as *
#import "core/option" as *
#import "core/test" as *
fn main %fn void i32 \void:
${body}
`);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const { main } = new WebAssembly.Instance(module, {}).exports;
    assert.equal(typeof main, "function");
    return (main as () => number)();
}

test("等値比較は長い共通接頭部でも Wasm の呼び出しスタックを使い切らない", () => {
    const prefix = "あ".repeat(16_666);
    const body = `    let a "${prefix}c"
    let b "${prefix}e"
    assert not eq a b
    assert not Eq::eq a b
    assert Eq::eq a a
    assert starts_with_at b 0 "${prefix}"
    len a`;
    assert.equal(run(body), 49_999);
});

function literal(text: string): string {
    return '"' + text.replaceAll("\0", "\\x00") + '"';
}

test("検索位置と文字境界を UTF-8 のバイト位置で照合する", () => {
    const texts = ["", "a\0bc", "あいあい", "e\u0301é", "𠮷文𠮷", "aaaab"];
    const checks: string[] = [];
    for (const text of texts) {
        const bytes = Buffer.from(text);
        const s = literal(text);
        checks.push(`assert eq ${bytes.length} len ${s}`);
        const boundaries = new Set([0]);
        let offset = 0;
        for (const scalar of text) {
            offset += Buffer.byteLength(scalar);
            boundaries.add(offset);
        }
        for (let i = -1; i <= bytes.length + 1; ++i) {
            checks.push(`assert eq ${bytes[i] ?? -1} unwrap_or byte_at ${s} ${i} -1`);
            checks.push(`${s} |> byte_at_or ${i} 256 |> eq ${bytes[i] ?? 256} |> assert`);
            checks.push(`assert eq ${boundaries.has(i)} is_char_boundary ${s} ${i}`);
        }
        for (const pat of ["", text, "あい", "いあ", "𠮷", "\0", "é", "aaab"]) {
            const index = bytes.indexOf(Buffer.from(pat));
            checks.push(`${s} |> find ${literal(pat)} |> unwrap_or -1 |> eq ${index} |> assert`);
        }
    }
    assert.equal(run([...checks, String(checks.length)].map(line => "    " + line).join("\n")), checks.length);
});

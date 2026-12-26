#!/usr/bin/env node
// 長い入力に対するスタック消費と、各確保要求の失敗時における所有権の処理を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const bytes = 32768;
const count = 4096;
const depth = 32;
const nested = Array.from({ length: depth + 1 }, (_, i) => "    ".repeat(i) + "x\n").join("");
const cases: ReadonlyArray<{ text: string, expected: number, minRequests?: number }> = [
    { text: "x ".repeat(count), expected: count + 2 },
    { text: "x\n".repeat(count), expected: 2 * count + 1 },
    { text: "\n".repeat(count), expected: 1 },
    { text: "12345 ".repeat(count), expected: count + 2 },
    { text: '"' + "x".repeat(bytes) + '"', expected: 3 },
    { text: '"' + "\\n".repeat(count) + '"', expected: 3 },
    { text: nested, expected: 4 * depth + 3, minRequests: 3 },
    { text: nested + "x", expected: 4 * depth + 5, minRequests: 3 },
    { text: "x\n        x\n    x", expected: -2, minRequests: 2 },
    { text: 'x "\\あ"', expected: -3, minRequests: 2 },
];

const source = String.raw`#entry main
#target core
#no_prelude
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/syntax/lexer" as *
#import "neplg2/core/syntax/token" as *
#import "alloc/collections/vec" as v
#import "core/result" as *
#import "core/math" as *

fn scan %fn i32 i32 \mode:
    let ident "${'x'.repeat(bytes)}"
    let spaces "${' '.repeat(bytes)}"
    let n ${bytes}
    match mode:
        -1:
            selfhost_token_end lex_ident_or_keyword_token "x" 0 0 1
        0:
            selfhost_token_end lex_ident_or_keyword_token ident 0 0 n
        1:
            lex_ident_end ident n 0
        2:
            lex_skip_trivia spaces n 0
        3:
            lex_find_lf ident n 0
        4:
            lex_line_indent_width spaces 0 n 4
        5:
            lex_line_end ident n 0
        _:
            -1

fn main %impure fn i32 i32 \mode:
    if:
        lt mode 6
        then:
            scan mode
        else:
            let text match mode:
${cases.map(({ text }, i) => `                ${i + 6}:\n                    ${JSON.stringify(text)}`).join("\n")}
                _:
                    ""
            match lex_all text:
                Result::Ok tokens:
                    let n v::len &tokens
                    v::free tokens
                    n
                Result::Err diag:
                    match diag.code:
                        SelfhostLexerDiagnosticCode::OutOfMemory:
                            -1
                        SelfhostLexerDiagnosticCode::IndentLevelMismatch:
                            -2
                        _:
                            -3
`;

let lexer: WebAssembly.Module | undefined;
function moduleForTests() {
    return lexer ??= compile(source, allocatorFiles());
}

test("識別子と空白の走査では一時文字列もバイトごとの集成型も確保しない", () => {
    const short = observe(moduleForTests(), -1);
    assert.equal(short.result, 1);
    for (let i = 0; i < 6; ++i) {
        const result = observe(moduleForTests(), i);
        assert.equal(result.result, bytes);
        assert.deepEqual(result.requests, []);
        assert.equal(result.aggregateBytes, i === 0 ? short.aggregateBytes : 0);
    }
});

test("長いトークン列、空行、複数階層の終了を処理し、エラー時も二つの Vec を解放する", () => {
    for (const [i, { expected, minRequests }] of cases.entries()) {
        const result = observe(moduleForTests(), i + 6);
        assert.equal(result.result, expected, `case ${i}`);
        assert.equal(result.live.size, 0);
        if (minRequests === undefined) continue;
        assert.ok(result.requests.length >= minRequests);
        for (let failure = 1; failure <= result.requests.length; ++failure) {
            const failed = observe(moduleForTests(), i + 6, failure);
            assert.equal(failed.result, -1, `case ${i}, request ${failure}`);
            assert.equal(failed.requests.length, failure);
            assert.equal(failed.live.size, 0);
        }
    }
});

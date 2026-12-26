#!/usr/bin/env node
// 字句解析を介さず、型検査が受け取ったトークンの復号と確保失敗を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const plain = "𠮷あA".repeat(4096);
const cases = [
    { body: plain, value: plain },
    { body: "あ\\n\\0\\x41\\xff\\t\\r\\\"\\\\𠮷", value: "あ\n\0Aÿ\t\r\"\\𠮷" },
    { body: "あ\\n".repeat(4096), value: "あ\n".repeat(4096) },
    { body: "prefix\\n本文\\xG1", error: "malformed" },
    { body: "prefix\\n本文\\xA", error: "malformed" },
    { body: "prefix\\n本文\\あ", error: "unsupported" },
];

const source = String.raw`#target core
#entry main
#no_prelude
#import "alloc/collections/vec" as v
#import "core/math" as *
#import "core/str" as text
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/check/expr/argument_payload" as *
#import "neplg2/core/check/expr/literal_payload" as *
#import "neplg2/core/syntax/ast/prefix_expr" as *
#import "neplg2/core/syntax/lexer/token_build" as *
#import "neplg2/core/syntax/token" as *
#import "neplg2/core/ty/ty" as *

fn main %impure fn i32 str \mode:
    let source match mode:
${cases.map(({ body }, i) => `        ${i}:\n            ${JSON.stringify('L"' + body + '"R')}`).join("\n")}
        _:
            ""
    let token selfhost_token_new TokenKind::StringLiteral 7 1 (sub (text::len source) 1)
    let item unwrap selfhost_expr_prefix_item_from_token token 0
    let empty %Vec SelfhostToken v::vec_empty
    match v::push empty token:
        Result::Err e:
            v::free v::vec_push_error_vec e
            "token"
        Result::Ok tokens:
            let decoded selfhost_literal_argument_checked_with_source &tokens source item 0 1 (selfhost_type_id_new 52)
            v::free tokens
            match decoded:
                Result::Ok argument:
                    match argument.kind:
                        SelfhostCheckedArgumentKind::StrLiteral value:
                            value
                        _:
                            "type"
                Result::Err e:
                    match e.kind:
                        SelfhostLiteralArgumentErrorKind::StringBuildFailed:
                            "builder"
                        SelfhostLiteralArgumentErrorKind::StringSliceFailed:
                            "slice"
                        SelfhostLiteralArgumentErrorKind::StringEscapeMalformed:
                            "malformed"
                        SelfhostLiteralArgumentErrorKind::StringEscapeUnsupported:
                            "unsupported"
                        _:
                            "error"
`;

function text({ result, memory }: ReturnType<typeof observe>) {
    const length = new DataView(memory.buffer).getUint32(result, true);
    return Buffer.from(memory.buffer, result + 4, length).toString("utf8");
}

test("リテラルの範囲内で復号し、不正なエスケープと確保失敗では中間領域を全て解放する", () => {
    const module = compile(source, allocatorFiles());
    for (const [mode, { body, value, error }] of cases.entries()) {
        const run = observe(module, mode);
        assert.equal(text(run), value ?? error);
        assert.deepEqual([...run.live], value ? [[run.result, Buffer.byteLength(value) + 4]] : []);
        assert.ok(run.requests.length >= 2);
        for (let i = 1; i <= run.requests.length; ++i) {
            const failed = observe(module, mode, i);
            assert.equal(text(failed), i === 1 ? "token" : body.includes("\\") ? "builder" : "slice");
            assert.deepEqual(failed.requests, run.requests.slice(0, i));
            assert.equal(failed.live.size, 0);
        }
    }
});

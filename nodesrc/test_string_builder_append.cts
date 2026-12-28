#!/usr/bin/env node
// 1 バイトの初期領域を使い切った後に再確保を失敗させ、入力の解放と戻り値を調べる。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const source = String.raw`#entry main
#target core
#no_prelude
#import "alloc/string/builder" as *
#import "core/option" as *
#import "core/result" as *

fn inspect_builder %fn StringBuilder str \sb:
    match string_builder_len_ref &sb:
        0:
            let released is_none string_builder_ptr_ref &sb
            string_builder_free sb
            if released then "empty" else "retained"
        _:
            sb_build sb

fn inspect_result %fn Result StringBuilder str str \result:
    match result:
        Result::Ok next:
            inspect_builder next
        Result::Err reason:
            reason

fn main %fn i32 str \mode:
    match string_builder_with_capacity_result 1:
        Result::Err reason:
            reason
        Result::Ok start:
            let sb start |> sb_append "="
            match mode:
                0: sb |> sb_append -2147483648 |> inspect_builder
                1: sb |> sb_append "-2147483648" |> inspect_builder
                2: sb |> sb_append_result -2147483648 |> inspect_result
                _: sb |> sb_append_result "-2147483648" |> inspect_result
`;

function text(run: ReturnType<typeof observe>) {
    const length = new DataView(run.memory.buffer).getUint32(run.result, true);
    return Buffer.from(run.memory.buffer, run.result + 4, length).toString("utf8");
}

test("StringBuilder の文字列と十進整数の追記は再確保に失敗しても入力の領域を一度だけ解放する", () => {
    const module = compile(source, allocatorFiles());
    const expected = "=-2147483648";
    for (const [mode, name] of ["sb_append i32", "sb_append str", "sb_append_result i32", "sb_append_result str"].entries()) {
        const ok = observe(module, mode);
        assert.equal(text(ok), expected, name);
        assert.deepEqual([...ok.live], [[ok.result, Buffer.byteLength(expected) + 4]], name);
        assert.equal(ok.frees, ok.requests.length - 1, name);

        // 確定時の文字列の確保と区別するため、再確保が 2 回目の要求であることを確認する。
        assert.equal(ok.requests[0], 1, name);
        assert.ok(ok.requests[1] >= Buffer.byteLength(expected), name);
        const failed = observe(module, mode, 2);
        assert.equal(text(failed), mode < 2 ? "empty" : "string.builder allocation failed", name);
        assert.deepEqual(failed.requests, ok.requests.slice(0, 2), name);
        assert.equal(failed.frees, 1, name);
        assert.equal(failed.live.size, 0, name);
    }
});

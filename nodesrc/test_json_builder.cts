#!/usr/bin/env node
// JSON の既存部分の再複製、確保失敗時のデータ欠落、所有領域の解放漏れを検出する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const imports = `#entry main
#target core
#import "alloc/encoding/json" as *
#import "core/math" as *
#import "core/result" as *
`;

function sequence(kind: "array" | "object") {
    const item = kind === "array" ? "json_number 1" : 'json_member "k" (json_number 1)';
    const quoted = kind === "array" ? 'json_string "あい\\n\\t𠮷"'
        : 'json_member "あい\\n\\t𠮷" (json_string "a\\nあい\\t𠮷")';
    return imports + String.raw`
fn main %fn i32 str \n:
    let mut state json_${kind}_new
    let mut i 0
    while lt i n:
        do:
            set state match state:
                Result::Err e:
                    Result::Err e
                Result::Ok b:
                    push b (${item})
            set i add i 1
    match state:
        Result::Err e:
            std_error_kind_str e
        Result::Ok b:
            if:
                eq n -1
                then:
                    free b
                    "cancel"
                else:
                    let last if (eq n -2) (push b (${quoted})) (Result::Ok b)
                    match last:
                        Result::Err e:
                            std_error_kind_str e
                        Result::Ok complete:
                            match finish complete:
                                Result::Err e:
                                    std_error_kind_str e
                                Result::Ok done:
                                    serialize done
`;
}

function output(run: ReturnType<typeof observe>): Buffer {
    const { result, memory } = run;
    const length = new DataView(memory.buffer).getUint32(result, true);
    return Buffer.from(memory.buffer, result + 4, length);
}

function check(module: WebAssembly.Module, input: number, expected: string) {
    const bytes = Buffer.from(expected);
    const run = observe(module, input);
    assert.deepEqual(output(run), bytes);
    assert.ok(run.aggregateBytes > 0);
    assert.deepEqual([...run.live], [[run.result, bytes.length + 4]]);
    assert.equal(run.frees, run.requests.length - 1);
    // バッファを倍増してから長さを確定する場合でも、要求量は出力長に比例する。
    const requested = run.requests.reduce((a, b) => a + b, 0);
    assert.ok(requested <= 6 * bytes.length + 12, `${bytes.length} バイトの出力に ${requested} バイトを要求`);
    assert.ok(run.requests.length <= Math.ceil(Math.log2(Math.max(bytes.length, 8))) + 1);
    for (let i = 1; i <= run.requests.length; i++) {
        const failed = observe(module, input, i);
        assert.equal(output(failed).toString("utf8"), "OutOfMemory", `入力 ${input} の ${i} 回目`);
        assert.deepEqual(failed.requests, run.requests.slice(0, i));
        assert.equal(failed.frees, i - 1);
        assert.equal(failed.live.size, 0);
    }
}

for (const kind of ["array", "object"] as const) {
    test(`JSON ${kind} の連続追加、確定、中止と各確保位置での失敗`, () => {
        const module = compile(sequence(kind), allocatorFiles());
        for (const n of [0, 1, 4, 16, 128, 512, 1024]) {
            const expected = kind === "array" ? "[" + Array(n).fill("1").join(",") + "]"
                : "{" + Array(n).fill('"k":1').join(",") + "}";
            check(module, n, expected);
        }
        const quoted = kind === "array" ? ["あい\n\t𠮷"] : { "あい\n\t𠮷": "a\nあい\t𠮷" };
        check(module, -2, JSON.stringify(quoted));
        const cancel = observe(module, -1);
        assert.equal(output(cancel).toString("utf8"), "cancel");
        assert.equal(cancel.live.size, 0);
        assert.equal(cancel.frees, cancel.requests.length);
    });
}

test("整数と文字列の直列化は確保失敗を呼び出し側へ返す", () => {
    const module = compile(imports + String.raw`
fn main %fn i32 str \n:
    let v if (eq n 0) (json_number -2147483648) (json_string "あい\n\t𠮷")
    match serialize v:
        Result::Ok text:
            text
        Result::Err e:
            std_error_kind_str e
`, allocatorFiles());
    check(module, 0, "-2147483648");
    check(module, 1, JSON.stringify("あい\n\t𠮷"));
});

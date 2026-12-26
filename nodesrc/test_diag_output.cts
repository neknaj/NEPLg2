#!/usr/bin/env node
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile, run }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

const input = `    let d:
        diag_warn "入力を確認"
        |> diag_with_span (Span 4 5 6)
        |> diag_add_note "補足"
        |> diag_add_help "修正案"
        |> diag_with_source "parser"
    let ds diags_push (diags_one d) (diag_info "完了")`;
const expected = "warn[warn]: 入力を確認\nat 4:5-6\n補足\nhelp: 修正案\nsource: parser\ninfo[info]: 完了\n";

test("ホストなしで生成した診断文と標準出力の UTF-8 表現が一致する", () => {
    const core = compile(String.raw`#entry main
#target core
#import "alloc/diag/error" as *
#import "alloc/diag/diag" as *
#import "core/str" as *
#import "core/test" as *
fn main %impure fn void i32 \void:
${input}
    let text diags_to_string ds
    assert eq text ${JSON.stringify(expected)}
    len text
`);
    assert.deepEqual(WebAssembly.Module.imports(core), []);
    const { main } = new WebAssembly.Instance(core, {}).exports;
    assert.equal((main as () => number)(), Buffer.byteLength(expected));

    const std = compile(String.raw`#entry main
#target std
#import "alloc/diag/error" as *
#import "std/diag" as *
fn main %impure fn void i32 \void:
${input}
    diags_print ds
    0
`);
    const { result, output, requests } = run(std, ({ bytes }) => ({ count: bytes.length }));
    assert.equal(result, 0);
    assert.equal(output, expected);
    assert.ok(requests.every(({ fd }) => fd === 1));
});

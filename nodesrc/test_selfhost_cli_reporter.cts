#!/usr/bin/env node
// 診断の変換と書き込みを区別し、単一・複数の各経路で確保失敗を注入する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const diagnostic = String.raw`
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/infra/span" as *
#import "core/result" as *
#import "core/math" as *

fn diagnostic %fn void SelfhostDiagnostic \void:
    let span source_span_new_unchecked 17 0 2147483647
    let label selfhost_diag_label_new span "行\n𠮷"
    selfhost_diag_error SelfhostDiagnosticCode::Parser SelfhostParserDiagnosticCode::TokenIndex "引数 \"x\""
    |> selfhost_diag_with_primary_label label
    |> selfhost_diag_with_note "入力\tあ"
`;

const expected = {
    severity: "error", code: "parser.token.index_unavailable", message: '引数 "x"',
    primary_label: { file_id: 17, start: 0, end: 2147483647, message: "行\n𠮷" }, note: "入力\tあ",
};
const human = 'error[parser.token.index_unavailable]: 引数 "x"\n  --> file 17:0..2147483647\n' +
    '  = label: 行\n𠮷\n  = note: 入力\tあ\n';

function text(run: ReturnType<typeof observe>): string {
    const { result, memory } = run;
    const length = new DataView(memory.buffer).getUint32(result, true);
    return Buffer.from(memory.buffer, result + 4, length).toString("utf8");
}

for (const format of ["human", "json"] as const) {
    test(`診断の件数と型に応じた ${format} 変換で、確保失敗を伝搬し所有領域を解放する`, () => {
        const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "neplg2/cli/reporter/render/collection" as *
#import "neplg2/cli/reporter/render/single" as *
${diagnostic}
fn content %fn Result str StdErrorKind str \result:
    match result:
        Result::Ok text:
            text
        Result::Err e:
            std_error_kind_str e

fn main %impure fn i32 str \n:
    let diag diagnostic
    if:
        lt n 0
        then:
            &diag |> render_${format} |> content
        else:
            let mut state %Result SelfhostDiagnostics StdErrorKind Result::Ok empty_diagnostics
            let mut i 0
            while lt i n:
                do:
                    set state match state:
                        Result::Ok items:
                            push_diagnostic items diag
                        Result::Err e:
                            Result::Err e
                    set i add i 1
            match state:
                Result::Err e:
                    std_error_kind_str e
                Result::Ok items:
                    let output render_${format} &items
                    free items
                    content output
`, allocatorFiles());
        assert.equal(WebAssembly.Module.imports(module).every(imp => imp.module === "probe"), true);
        for (const n of [-1, 0, 1, 2, 64]) {
            const output = format === "human" ? human.repeat(n < 0 ? 1 : n)
                : JSON.stringify(n < 0 ? expected : Array(n).fill(expected));
            const run = observe(module, n);
            assert.equal(text(run), output);
            // 最終的な不変文字列だけを保持し、途中の診断ごとの文字列を確保しない。
            assert.deepEqual([...run.live], output === "" ? [] : [[run.result, Buffer.byteLength(output) + 4]]);
            for (let i = 1; i <= run.requests.length; ++i) {
                const failed = observe(module, n, i);
                assert.equal(text(failed), "OutOfMemory", `入力 ${n} の ${i} 回目`);
                assert.deepEqual(failed.requests, run.requests.slice(0, i));
                assert.equal(failed.live.size, 0);
            }
        }
    });

    test(`診断の ${format} 変換に失敗した場合は書き込まず、書き込み失敗も呼び出し側へ返す`, () => {
        const module = compile(String.raw`#entry main
#target std
#import "neplg2/cli/reporter" as *
${diagnostic}
fn main %impure fn void i32 \void:
    let diag diagnostic
    match &diag |> write_${format === "human" ? "human_stderr" : "json_stdout"}:
        Result::Ok _:
            0
        Result::Err e:
            match e:
                StdErrorKind::OutOfMemory:
                    1
                _:
                    2
`, allocatorFiles());
        const writes: number[] = [];
        const wasi = {
            fd_write(fd: number) { writes.push(fd); return 29; },
            fd_read() { throw new Error("unexpected fd_read"); },
            proc_exit() { throw new Error("unexpected proc_exit"); },
        };
        const imports = { wasi_snapshot_preview1: wasi };
        const run = observe(module, 0, 0, imports);
        assert.equal(run.result, 2);
        assert.deepEqual(writes, [format === "human" ? 2 : 1]);
        assert.ok(run.requests.length > 0);
        assert.equal(run.live.size, 0);
        writes.length = 0;
        for (let i = 1; i <= run.requests.length; ++i) {
            const failed = observe(module, 0, i, imports);
            assert.equal(failed.result, 1, `${i} 回目`);
            assert.deepEqual(writes, []);
            assert.equal(failed.live.size, 0);
        }
    });
}

#!/usr/bin/env node
// エラー分岐と未読の入力ストリームの終了時に、バッファの解放を観測する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const header = String.raw`#entry main
#target std
#import "alloc/io" as *
#import "alloc/diag/error" as *
#import "core/result" as *
#import "std/io" as *
#import "std/streamio" as *

fn main %impure fn void i32 \void:
    let bytes io_bytebuf_from_str "あ"
`;

function check(body: string, requests: number[]) {
    const module = compile(header + body, allocatorFiles());
    const writes: number[] = [];
    const wasi: WebAssembly.ModuleImports = {};
    for (const { module: name, name: field } of WebAssembly.Module.imports(module)) {
        if (name === "wasi_snapshot_preview1") {
            wasi[field] = () => { throw new Error(`unexpected WASI call to ${field}`); };
        }
    }
    wasi.fd_write = (fd: number) => { writes.push(fd); return 29; };
    const observed = observe(module, 0, 0, { wasi_snapshot_preview1: wasi });
    assert.equal(observed.result, 17);
    assert.deepEqual(writes, requests);
    assert.ok(observed.requests.length > 0);
    assert.equal(observed.live.size, 0);
    assert.equal(observed.frees, observed.requests.length);
}

for (const input of ["open bytes", "(ReadStream::Bytes bytes)"]) {
    test(`未読の入力を閉じるとバッファを解放する ${input}`, () => {
        check(`    match close ${input}:
            Result::Ok _:
                17
            Result::Err _:
                1
`, []);
    });
}

for (const [target, requests] of [
    ["write WriteStream::Fs bytes", []],
    ["WriteStream::Stdio |> write bytes", [1]],
    ["write WriteStream::Stderr bytes", [2]],
] as const) {
    test(`書き込み失敗時にバッファを解放する ${target}`, () => {
        check(`    match ${target}:
            Result::Ok _:
                1
            Result::Err _:
                17
`, [...requests]);
    });
}

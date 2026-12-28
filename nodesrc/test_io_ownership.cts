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
#import "std/streamio/writer/state" as { StreamWriterErrorKind, StreamWriterTargetKind }
#import "alloc/io/bytebuilder" as *
#import "core/math" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let bytes unwrap_ok from_str "あ"
`;

function outputImports(module: WebAssembly.Module): WebAssembly.ModuleImports {
    const wasi: WebAssembly.ModuleImports = {};
    for (const { module: name, name: field } of WebAssembly.Module.imports(module)) {
        if (name === "wasi_snapshot_preview1") {
            wasi[field] = () => { throw new Error(`unexpected WASI call to ${field}`); };
        }
    }
    return wasi;
}

function check(body: string, requests: number[], failAt = 0, input = "あ") {
    const module = compile(header.replace('"あ"', JSON.stringify(input)) + body, allocatorFiles());
    const writes: number[] = [];
    const wasi = outputImports(module);
    wasi.fd_write = (fd: number) => { writes.push(fd); return 29; };
    const observed = observe(module, 0, failAt, { wasi_snapshot_preview1: wasi });
    assert.equal(observed.result, 17);
    assert.deepEqual(writes, requests);
    assert.ok(observed.requests.length > 0);
    assert.equal(observed.live.size, 0);
    if (failAt > 0) assert.equal(observed.requests.length, failAt, "失敗後にバッファを再確保した");
    assert.equal(observed.frees, observed.requests.length - (failAt > 0 ? 1 : 0));
    return observed.requests;
}

for (const input of ["open bytes", "ReadStream::Bytes bytes"]) {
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

// 要求の順は入力 3 バイト、出力バッファ 4096 バイト、WASI の iovec と書き込み量の領域 12 バイトである。
for (const [target, reason, fds, failAt, expected] of [
    ["Fs", "UnsupportedTarget", [], 0, [3]],
    ["Stdio", "BufferAllocFailed", [], 2, [3, 4096]],
    ["Stdio", "WriteFailed", [], 3, [3, 4096, 12]],
    ["Stdio", "WriteFailed", [1], 0, [3, 4096, 12]],
    ["Stderr", "WriteFailed", [2], 0, [3, 4096, 12]],
] as const) {
    test(`${reason} の後で評価済みの ByteBuf と出力先を解放する ${target} failAt=${failAt}`, () => {
        const sizes = check(`    let sent:
        open WriteStream::${target}
        |> write "先頭"
        |> flush
        |> writeln bytes
        |> close
    match sent:
        Result::Ok _: 1
        Result::Err e:
            match kind &e:
                StreamWriterErrorKind::${reason}:
                    discard e
                    17
                _:
                    discard e
                    2
`, [...fds], failAt);
        assert.deepEqual(sizes, expected);
    });
}

test("初期化で領域を確保できない場合は回収する出力先がない", () => {
    const sizes = check(`    match close write open WriteStream::Stdio bytes:
        Result::Ok _: 1
        Result::Err e:
            match recover e:
                Option::None: 17
                Option::Some w:
                    discard w
                    2
`, [], 2);
    assert.deepEqual(sizes, [3, 4096]);
});

for (const [operation, size, pending] of [
    ['write write open WriteStream::Stderr "先頭" bytes', 4097, 6],
    ["writeln open WriteStream::Stderr bytes", 4096, 4096],
] as const) {
    test(`再確保に失敗したら追記済みの ${pending} バイトを回収し、入力と出力先を解放する`, () => {
        const sizes = check(`    match close ${operation}:
        Result::Ok _: 1
        Result::Err e:
            match kind &e:
                StreamWriterErrorKind::AppendFailed:
                    match recover e:
                        Option::None: 2
                        Option::Some w:
                            let destination target &w
                            let count len buffer &w
                            discard w
                            match destination:
                                StreamWriterTargetKind::Stderr:
                                    if eq count ${pending} 17 4
                                StreamWriterTargetKind::Stdout: 5
                _:
                    discard e
                    3
`, [], 3, "x".repeat(size));
        assert.deepEqual(sizes.slice(0, 2), [size, 4096]);
        assert.ok(sizes[2] >= 4097);
    });
}

// 負の入力は出力エラーを通知しない print と eprint、正の入力は Result を返す出力を選ぶ。
test("ByteBuf の出力は成功、ホストエラー、作業領域の確保失敗の各経路で入力を一度だけ解放する", () => {
    const module = compile(String.raw`#entry main
#target std
#import "alloc/io/bytebuf" as *
#import "alloc/diag/error" as *
#import "core/math" as *
#import "core/result" as *
#import "std/stdio" as *

#extern "test" "route" fn test_route %impure fn void i32

fn main %impure fn void i32 \void:
    let route test_route
    let bytes unwrap_ok from_str "あ"
    if lt route 0:
        then:
            if eq route -1:
                then: print bytes
                else: eprint bytes
            23
        else:
            let sent:
                if eq route 1:
                    then: write_stdout bytes
                    else: if eq route 2 write_stderr bytes write_fd route bytes
            match sent:
                Result::Ok _: 0
                Result::Err cause:
                    match cause:
                        StdErrorKind::IoError: 1
                        StdErrorKind::OutOfMemory: 2
                        _: 3
`, allocatorFiles());
    const input = Buffer.from("あ");
    for (const route of [1, 2, 9, -1, -2]) {
        for (const [failAt, errno, expected] of [[0, 0, 0], [0, 29, 1], [2, 0, 2]] as const) {
            const context = "route=" + route + " failAt=" + failAt + " errno=" + errno;
            const writes: number[] = [];
            let memory: WebAssembly.Memory | undefined;
            const wasi = outputImports(module);
            wasi.fd_write = (fd: number, iov: number, count: number, written: number) => {
                writes.push(fd);
                assert.equal(writes.length, 1, context);
                assert.equal(count, 1, context);
                assert.ok(memory);
                const view = new DataView(memory.buffer);
                const ptr = view.getUint32(iov, true);
                const size = view.getUint32(iov + 4, true);
                assert.deepEqual(Buffer.from(memory.buffer, ptr, size), input, context);
                if (errno) return errno;
                view.setUint32(written, size, true);
                return 0;
            };
            const run = observe(module, 0, failAt, {
                test: { route: () => route },
                wasi_snapshot_preview1: wasi,
            }, value => { memory = value; });
            assert.equal(run.result, route < 0 ? 23 : expected, context);
            assert.deepEqual(writes, failAt ? [] : [Math.abs(route)], context);
            assert.deepEqual(run.requests, [input.length, 12], context);
            assert.equal(run.frees, failAt ? 1 : 2, context);
            assert.equal(run.live.size, 0, context);
        }
    }
});

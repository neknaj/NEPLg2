#!/usr/bin/env node
// 同じ入力と配置を計数と書き込みに渡す。各段階でエラーを発生させ、最初の診断と領域の解放を調べる。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const source = String.raw`#entry main
#target core
#no_prelude
#import "compiler/backend/common/output" as output
#import "compiler/backend/common/output" as { Output, OutputError, byte, reject }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/result" as *

fn payload %fn Output fn &i32 fn &i32 Output \out\value\mode:
    match out:
        Output::Count n:
            match *mode:
                1: reject Output::Count n 17
                2: Output::Count -1
                3: output::reserve 3
                4: Output::Count n
                5: output::advance n 2
                _: byte Output::Count n *value
        Output::Write builder:
            let destination Output::Write builder
            match *mode:
                4: destination
                6: destination |> byte *value |> reject 23 |> reject 24
                _: byte destination *value
        Output::Failed _: Output::Failed OutputError::Rejected 31

fn main %fn i32 i32 \mode:
    let value 42
    match output::encode &value &mode @payload:
        Result::Ok bytes:
            let result add mul len &bytes 100 byte_at_or &bytes 0 0
            free bytes
            result
        Result::Err error:
            match error:
                OutputError::TooLarge: -1
                OutputError::LengthMismatch: -2
                OutputError::Rejected index: index
                OutputError::Buffer kind:
                    match kind:
                        StdErrorKind::OutOfMemory: -3
                        _: -4
`;

test("符号化の計数と書き込みが同じ長さになり、失敗時も出力バッファを解放する", () => {
    const module = compile(source, { ...compilerSources("alloc/io/endian/little"), ...allocatorFiles() });
    const check = (mode: number, expected: number, requests: number[], failAt = 0) => {
        const run = observe(module, mode, failAt);
        assert.equal(run.result, expected, `mode=${mode}, failAt=${failAt}`);
        assert.deepEqual(run.requests, requests);
        assert.equal(run.live.size, 0);
    };
    check(0, 142, [1]);
    check(1, 17, []);  // 計数時に命令を拒否する。
    check(2, -1, []);  // 負の長さを拒否する。
    check(3, -2, [3]); // 計数時に返されたバッファを解放する。
    check(4, 0, []);   // 空の出力には領域を確保しない。
    check(5, -2, [2]); // 書き込みが予測より短い。
    check(6, 23, [1]); // 書き込み後に発生した最初のエラーを保持する。
    check(0, -3, [1], 1); // 確保失敗時に符号化を再開すると 31 を返す。
});

#!/usr/bin/env node
// 同じ Wasm に書き込み量の異なるホストを接続し、受理したバイト列とエラーを照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile, run }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

test("十進表記の桁数と各位置の ASCII コードは外部関数を使わずに計算できる", () => {
    const module = compile(String.raw`#entry main
#target core
#indent 4
#import "core/math/i32/decimal" as decimal
#import "core/test" as *

fn main %fn void unit \void:
    assert_eq 11 decimal::len -2147483648
    assert_eq 45 decimal::byte_at -2147483648 0
    assert_eq 50 decimal::byte_at -2147483648 1
    assert_eq 56 decimal::byte_at -2147483648 10
`);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const { exports } = new WebAssembly.Instance(module);
    (exports.main as () => void)();
});

test("print と println は str、i32、1 バイト出力を区別する", () => {
    const module = compile(String.raw`#entry main
#target std
#indent 4
#import "std/stdio" as *

fn main %impure fn void unit \void:
    print "値="
    65 |> print
    print_byte 65
    println ""
    -2147483648 |> println
    print 2147483647
    println 0
`);
    const expected = "値=65A\n-2147483648\n21474836470\n";
    for (const cap of [Infinity, 1, 2, 5]) {
        const { output, requests } = run(module, ({ bytes }) => ({ count: Math.min(cap, bytes.length) }));
        assert.equal(output, expected);
        assert.ok(requests.every(r => r.fd === 1 && r.bytes.length > 0));
    }
});

test("i32 の桁数が変わる境界で、全量を受理するホストに 1 行を 1 回で渡す", () => {
    const values = [-2147483648, -2147483647, -2000000000, 0, 2000000000, 2147483646, 2147483647];
    for (let n = 1; n <= 1_000_000_000; n *= 10) {
        for (const x of [n - 1, n, n + 1]) values.push(x, -x);
    }
    const calls = values.map((v, i) => i % 2 === 0 ? `    println ${v}` : `    ${v} |> println`);
    const module = compile(String.raw`#entry main
#target std
#indent 4
#import "std/stdio/print" as *

fn main %impure fn void unit \void:
${calls.join("\n")}
`);
    const { requests } = run(module, ({ bytes }) => ({ count: bytes.length }));
    assert.deepEqual(requests.map(r => [r.fd, r.bytes.toString()]), values.map(v => [1, v + "\n"]));
});

test("部分書き込み後は未出力の範囲だけを渡し、不正な書き込み量と errno を区別する", () => {
    const module = compile(String.raw`#entry main
#target std
#indent 4
#import "core/result" as *
#import "std/io/write" as *

fn main %impure fn void i32 \void:
    match write_decimal 2 -2147483648 true:
        Result::Ok _:
            0
        Result::Err cause:
            match cause:
                WriteError::InvalidInput:
                    -1
                WriteError::OutOfMemory:
                    -2
                WriteError::InvalidCount:
                    -3
                WriteError::Host errno:
                    errno
`);
    const full = "-2147483648\n";
    for (const [response, expected] of [
        [{ count: 0 }, -3],
        [{ count: full.length - 3 + 1 }, -3],
        [{ errno: 29 }, 29],
        [{ count: full.length - 3 }, 0],
    ] as const) {
        const { requests, result, output } = run(module, (_, i) => i === 0 ? { count: 3 } : response);
        assert.equal(result, expected);
        assert.equal(output, expected === 0 ? full : full.slice(0, 3));
        assert.deepEqual(requests.map(r => [r.fd, r.bytes.toString()]), [[2, full], [2, full.slice(3)]]);
    }
});

test("write と writeln は出力先と値の型から直接出力とバッファ付き出力を選ぶ", () => {
    const module = compile(String.raw`#entry main
#target std
#indent 4
#import "core/result" as *
#import "std/stdio" as *
#import "std/io" as *
#import "std/streamio" as *

fn main %impure fn void i32 \void:
    let _ write StdoutStream unit "値="
    let _ StdoutStream unit |> writeln -2147483648
    let _ write StderrStream unit 65
    let _ writeln StderrStream unit 0
    let _ write WriteStream::Stdio 65
    let _ WriteStream::Stderr |> writeln 2147483647
    let buffered:
        open WriteStream::Stdio
        |> write "buffer="
        |> writeln -42
        |> close
    match buffered:
        Result::Ok _: 0
        Result::Err e:
            discard e
            1
`);
    const direct = [[1, "値="], [1, "-2147483648\n"], [2, "65"], [2, "0\n"], [1, "65"], [2, "2147483647\n"]];
    for (const cap of [Infinity, 1, 3]) {
        const { requests, result, output } = run(module, ({ bytes }) => ({ count: Math.min(cap, bytes.length) }));
        assert.equal(result, 0);
        assert.equal(output, "値=-2147483648\n650\n652147483647\nbuffer=-42\n");
        if (cap === Infinity) {
            assert.deepEqual(requests.slice(0, direct.length).map(r => [r.fd, r.bytes.toString()]), direct);
            assert.ok(requests.slice(direct.length).every(r => r.fd === 1));
        }
    }
});

test("writeln は部分書き込み後の停止とホストエラーを出力先のエラーとして返す", () => {
    const module = compile(String.raw`#entry main
#target std
#indent 4
#import "core/result" as *
#import "alloc/diag/error/types" as *
#import "std/streamio/output" as *

fn main %impure fn void i32 \void:
    match writeln StderrStream unit -123:
        Result::Ok _: 1
        Result::Err e:
            match e:
                StdErrorKind::IoError: 42
                _: 2
`);
    for (const response of [{ count: 0 }, { count: 4 }, { errno: 29 }] as const) {
        const { requests, result, output } = run(module, (_, i) => i === 0 ? { count: 2 } : response);
        assert.equal(result, 42);
        assert.equal(output, "-1");
        assert.deepEqual(requests.map(r => [r.fd, r.bytes.toString()]), [[2, "-123\n"], [2, "23\n"]]);
    }
});

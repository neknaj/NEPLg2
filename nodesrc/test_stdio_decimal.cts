#!/usr/bin/env node
// 同じ Wasm に書き込み量の異なるホストを接続し、受理したバイト列とエラーを照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { before, test }: typeof import("node:test") = require("node:test");
const { loadCompilerFromCandidates } = require("./compiler_loader.js");
const { candidateDistDirs } = require("./util_paths.js");

type Compiler = {
    compile_source_with_vfs_and_profile(
        path: string, source: string, files: Record<string, string>, profile: string,
    ): Uint8Array<ArrayBuffer>;
};

let compiler: Compiler;
before(async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    compiler = new api.CompilerSession();
});

function compile(source: string): WebAssembly.Module {
    const wasm = compiler.compile_source_with_vfs_and_profile("/virtual/entry.nepl", source, {}, "release");
    return new WebAssembly.Module(wasm);
}

type Response = { count: number } | { errno: number };
type Write = { fd: number, bytes: Buffer };
type Reply = (attempt: Write, index: number) => Response;

function run(module: WebAssembly.Module, reply: Reply) {
    const requests: Write[] = [];
    const accepted: Buffer[] = [];
    const { exports } = new WebAssembly.Instance(module, {
        wasi_snapshot_preview1: {
            fd_read() { throw new Error("unexpected fd_read"); },
            proc_exit(code: number) { throw new Error(`unexpected proc_exit(${code})`); },
            fd_write(fd: number, iov: number, n: number, written: number) {
                assert.ok(requests.length < 8192, "fd_write failed to make progress");
                const view = new DataView((exports.memory as WebAssembly.Memory).buffer);
                const parts: Buffer[] = [];
                for (let j = 0; j < n; ++j) {
                    const address = view.getUint32(iov + 8 * j, true);
                    const length = view.getUint32(iov + 8 * j + 4, true);
                    parts.push(Buffer.from(view.buffer, address, length));
                }
                const bytes = Buffer.concat(parts);
                const next = reply({ fd, bytes }, requests.length);
                requests.push({ fd, bytes });
                if ("errno" in next) return next.errno;
                if (next.count <= bytes.length) accepted.push(bytes.subarray(0, next.count));
                view.setUint32(written, next.count, true);
                return 0;
            },
        },
    });
    const result = (exports.main as () => number | undefined)();
    return { result, requests, output: Buffer.concat(accepted).toString("utf8") };
}

test("十進表記の桁数と各位置の ASCII コードは外部関数を使わずに計算できる", () => {
    const module = compile(String.raw`#entry main
#target core
#indent 4
#import "core/math/i32/decimal" as decimal
#import "core/test" as *

fn main %fn void unit \void:
    assert_eq_i32 11 decimal::len -2147483648
    assert_eq_i32 45 decimal::byte_at -2147483648 0
    assert_eq_i32 50 decimal::byte_at -2147483648 1
    assert_eq_i32 56 decimal::byte_at -2147483648 10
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

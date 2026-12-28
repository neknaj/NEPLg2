#!/usr/bin/env node

// WASI Preview 1 の fd_readdir だけを実装し、OS に依存せずにページの再開位置を確認する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

const source = String.raw`#entry main
#target wasi
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
#import "core/str" as text
#import "core/test" as *
#import "std/fs/dir/read_fd" as *
#import "std/fs/error" as *

fn check_names %impure fn Vec str i32 \names:
    assert_eq 3 v::len &names
    assert_eq "A" unwrap v::get &names 0
    let long unwrap v::get &names 1
    let count text::len long
    assert_eq 122 text::byte_at_or long 0 -1
    assert_eq 122 text::byte_at_or long sub count 1 -1
    assert_eq "あい" unwrap v::get &names 2
    v::free names
    count

fn main %impure fn void i32 \void:
    let typed fs_read_dir_fd 7
    let raw fs_read_dir_fd_raw_errno 7
    match typed:
        Result::Ok names:
            let count check_names names
            assert_eq count check_names unwrap_ok raw
            count
        Result::Err cause:
            match fs_error_operation &cause:
                FsOperation::ReadDirFd: unit
                _: test_fail "失敗した操作が列挙と異なる"
            let code fs_error_to_errno cause
            assert_eq code unwrap_err raw
            match fs_error_errno &cause:
                Option::Some errno:
                    assert_eq code errno
                    assert is_none fs_error_std_error &cause
                    code
                Option::None:
                    assert is_some fs_error_std_error &cause
                    sub 0 code
`;

function entry(next: bigint, name: string, kind = 4): Buffer {
    const bytes = Buffer.from(name, "utf8");
    const head = Buffer.alloc(24);
    head.writeBigUInt64LE(next, 0);
    head.writeUInt32LE(bytes.length, 16);
    head[20] = kind;
    return Buffer.concat([head, bytes]);
}

test("ディレクトリの列挙で完全な項目だけを確定し、最後の 64 ビットの cookie から再開する", () => {
    const files = loadStdlibVfsFromFs(path.resolve(__dirname, "..", "stdlib"));
    const module = compile(source, files);
    const resume = 0x81234567fedcba98n;
    const tail = Buffer.concat([entry(77n, "あい"), entry(81n, "A")]);
    const dots = Buffer.concat([entry(1n, ".", 3), entry(2n, "..", 3)]);
    function exercise(page: (cookie: bigint, capacity: number) => Buffer | number | { reported: number }) {
        const cookies: bigint[] = [];
        let memory: WebAssembly.Memory;
        const instance = new WebAssembly.Instance(module, {
            wasi_snapshot_preview1: {
                proc_exit(code: number) { assert.fail("unexpected proc_exit " + code); },
                fd_readdir(fd: number, ptr: number, capacity: number, raw: bigint, count: number) {
                    assert.equal(fd, 7);
                    assert.ok(cookies.length < 4, "列挙の再開位置が進まない");
                    const cookie = BigInt.asUintN(64, raw);
                    cookies.push(cookie);
                    const result = page(cookie, capacity);
                    if (typeof result === "number") return result;
                    const bytes = new DataView(memory.buffer);
                    if (Buffer.isBuffer(result)) {
                        assert.ok(result.length <= capacity);
                        new Uint8Array(memory.buffer, ptr, capacity).set(result);
                        bytes.setUint32(count, result.length, true);
                    } else {
                        bytes.setUint32(count, result.reported, true);
                    }
                    return 0;
                },
            },
        });
        memory = instance.exports.memory as WebAssembly.Memory;
        const result = (instance.exports.main as () => number)();
        return { result, cookies };
    }

    // 項目間、ヘッダーの途中、UTF-8 の先頭バイトの直後でページを分割する。
    for (const remaining of [0, 17, 23, 24, 25, 29]) {
        let length = 0;
        const actual = exercise((cookie, capacity) => {
            if (cookie === resume) return tail;
            assert.equal(cookie, 0n);
            length = capacity - dots.length - 24 - remaining;
            assert.ok(length > 0);
            return Buffer.concat([dots, entry(resume, "z".repeat(length)), tail.subarray(0, remaining)]);
        });
        assert.deepEqual(actual, { result: length, cookies: [0n, resume, 0n, resume] });
    }

    // 不完全な最終ページ、再開位置が進まないページ、巨大な 1 件を区別する。
    const failed = (errno: number) => ({ result: -errno, cookies: [0n, 0n] });
    assert.deepEqual(exercise(() => tail.subarray(0, 25)), failed(28));
    for (const reported of [0x7fff_ffff, 0xffff_ffff]) {
        const oversized = entry(1n, "x");
        oversized.writeUInt32LE(reported, 16);
        assert.deepEqual(exercise(() => oversized), failed(28));
    }
    assert.deepEqual(exercise((_, cap) => ({ reported: cap + 1 })), failed(28));
    assert.deepEqual(exercise(() => ({ reported: 0xffff_ffff })), failed(28));
    assert.deepEqual(exercise((_, cap) => entry(0n, "z".repeat(cap - 24))), failed(28));
    assert.deepEqual(exercise((_, cap) => entry(1n, "z".repeat(cap)).subarray(0, cap)), failed(37));
    const invalid = entry(1n, "x");
    invalid[24] = 0xff;
    assert.deepEqual(exercise(() => invalid), failed(84));

    // 前のページに残ったバイトで欠落したヘッダーや名前を補ってはならない。
    for (const last of [tail.subarray(0, 23), tail.subarray(0, 29), tail.subarray(0, -1), 76]) {
        const actual = exercise((cookie, cap) => cookie === resume
            ? last : entry(resume, "z".repeat(cap - 24)));
        assert.deepEqual(actual, { result: last === 76 ? 76 : -28, cookies: [0n, resume, 0n, resume] });
    }

    // 同じ数値を返す場合もホストの失敗と受信後の検査の失敗を区別する。
    for (const errno of [12, 25, 28, 37, 48, 52, 76]) {
        assert.deepEqual(exercise(() => errno), { result: errno, cookies: [0n, 0n] });
    }
});

#!/usr/bin/env node
// MemoryFs の保存形式を独立したバイト列と照合し、各確保要求を 1 回ずつ失敗させる。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

const source = String.raw`#entry main
#target core
#no_prelude
#import "alloc/fs/memory" as fs
#import "alloc/fs/memory" as { MemoryLimits }
#import "alloc/fs/snapshot" as snapshot
#import "alloc/fs/snapshot" as { SnapshotError }
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "alloc/io/bytebuilder" as *
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
#extern "sample" "read" fn read %impure fn i32 i32
#extern "sample" "emit" fn emit %impure fn i32 impure fn i32 unit

fn storage %fn StdErrorKind i32 \reason:
    match reason:
        StdErrorKind::OutOfMemory: 1
        _: -1

fn status %fn SnapshotError i32 \error:
    match error:
        SnapshotError::Storage reason: storage reason
        SnapshotError::FileSystem failure:
            match failure.detail:
                Option::Some reason: storage reason
                Option::None: -2
        SnapshotError::DuplicatePath _: 2
        SnapshotError::ChecksumMismatch: 3
        _: -3

fn collect %impure fn i32 impure fn &ByteBuf unit \stream\bytes:
    let mut i 0
    while lt i buf::len bytes:
        do:
            emit stream buf::byte_at_or bytes i -1
            set i add i 1

fn round_trip %impure fn &ByteBuf i32 \input:
    match snapshot::decode input MemoryLimits 2 1 64:
        Result::Err e: status e
        Result::Ok restored:
            let encoded snapshot::encode &restored
            fs::free restored
            match encoded:
                Result::Err e: status e
                Result::Ok bytes:
                    collect 0 &bytes
                    buf::free bytes
                    0

fn main %impure fn i32 i32 \size:
    let mut out unwrap_ok byte_builder_with_capacity size
    let mut i 0
    while lt i size:
        do:
            set out unwrap_ok push out read i
            set i add i 1
    let input unwrap_ok finish out
    let result round_trip &input
    collect 1 &input
    buf::free input
    result
`;

function word(n: number) {
    const bytes = Buffer.alloc(4);
    bytes.writeUInt32LE(n >>> 0);
    return bytes;
}

function snapshot(secondName: string) {
    const first = Buffer.from([0, 255, 128]);
    const second = Buffer.alloc(32, 65);
    const payload = Buffer.concat([
        Buffer.from("NMFS"), word(1), word(2), word(first.length + second.length),
        word(2), word(1), word(first.length), Buffer.from("a"), first,
        word(2), word(1), word(second.length), Buffer.from(secondName), second,
    ]);
    let hash = 0x811c9dc5;
    for (const byte of payload) hash = Math.imul(hash ^ byte, 16777619);
    return Buffer.concat([payload, word(hash)]);
}

test("MemoryFs の復元と再保存で確保に失敗しても入力を保持し、所有者を解放する", () => {
    const files = loadStdlibVfsFromFs(path.resolve(__dirname, "..", "stdlib"));
    const module = compile(source, { ...files, ...allocatorFiles(files) });

    function exercise(input: Buffer, status: number, failAt = 0) {
        const label = JSON.stringify({ status, failAt });
        const streams: number[][] = [[], []];
        const run = observe(module, input.length, failAt, {
            sample: {
                read(index: number) {
                    assert.ok(index >= 0 && index < input.length, label);
                    return input[index];
                },
                emit(stream: number, value: number) {
                    assert.ok(value >= 0 && value < 256, label);
                    streams[stream].push(value);
                },
            },
        });
        assert.equal(run.result, status, label);
        assert.deepEqual(Buffer.from(streams[0]), status === 0 ? input : Buffer.alloc(0), label);
        assert.deepEqual(Buffer.from(streams[1]), input, label);

        // str は Copy であり、確定した文字列の個別解放 API はない。各パスの長さヘッダと
        // 本文を照合し、索引、ファイル本文、入力、出力が残る場合と区別する。
        const memory = Buffer.from(run.memory.buffer);
        const paths: string[] = [];
        for (const [ptr, size] of run.live) {
            assert.equal(size, 5, label);
            assert.equal(memory.readUInt32LE(ptr), 1, label);
            paths.push(memory.toString("utf8", ptr + 4, ptr + 5));
        }
        const names = status === 2 ? ["a", "a"] : ["a", "b"];
        assert.deepEqual(paths, names.slice(0, paths.length), label);
        assert.equal(run.frees + run.live.size, run.requests.length - Number(failAt > 0), label);
        return run.requests;
    }

    const original = snapshot("b");
    const requests = exercise(original, 0);
    assert.ok(requests.length > 2);
    assert.equal(requests[0], original.length);
    assert.equal(requests[requests.length - 1], original.length);

    // 先頭の確保は呼び出し側の入力用である。復元と出力の各要求を個別に失敗させる。
    for (let failAt = 2; failAt <= requests.length; ++failAt) {
        assert.deepEqual(exercise(original, 1, failAt), requests.slice(0, failAt));
    }
    exercise(snapshot("a"), 2);
    const damaged = Buffer.from(original);
    damaged[damaged.length - 5] ^= 1;
    assert.deepEqual(exercise(damaged, 3), [damaged.length]);
});

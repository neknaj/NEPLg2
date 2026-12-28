#!/usr/bin/env node
// ビルダーの初回確保は成功させ、追記に必要な最初の再確保だけを失敗させる。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

const source = String.raw`#entry main
#target core
#no_prelude
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
#extern "sample" "operation" fn operation %fn void i32
#extern "sample" "recovered" fn recovered %impure fn i32 impure fn i32 unit
#extern "sample" "byte" fn send %impure fn i32 unit

fn attempt %fn ByteBuilder fn i32 Result ByteBuilder ByteBuilderError \builder\kind:
    match kind:
        0: push builder %char 'A'
        1: push builder %char '¢'
        2: push builder %char 'あ'
        3: push builder %char '\u{1F4AF}'
        4: push_ascii builder 'A'
        5: push builder %i32 'あ'
        _: push_ascii builder 'あ'

fn collect %impure fn ByteBuilder unit \builder:
    let bytes unwrap_ok finish builder
    let mut i 0
    while lt i len &bytes:
        do:
            send unwrap byte_at &bytes i
            set i add i 1
    free bytes

fn main %impure fn i32 i32 \capacity:
    let buffer unwrap_ok byte_builder_with_capacity capacity
    let prefix unwrap_ok push buffer 42
    let kind operation
    match attempt prefix kind:
        Result::Ok complete:
            collect complete
            0
        Result::Err error:
            let reason error_kind &error
            let original byte_builder_error_builder error
            recovered len &original cap &original
            match reason:
                StdErrorKind::OutOfMemory:
                    collect unwrap_ok attempt original kind
                    1
                StdErrorKind::InvalidOperation:
                    collect original
                    2
                _:
                    free original
                    -1
`;

test("文字の途中で空き容量を使い切る場合も、確保失敗後に同じ文字を一度だけ追記できる", () => {
    const root = path.resolve(__dirname, "..", "stdlib");
    const module = compile(source, { ...loadStdlibVfsFromFs(root), ...allocatorFiles() });
    function run(kind: number, capacity: number, failAt: number) {
        const recovered: number[][] = [], bytes: number[] = [];
        const result = observe(module, capacity, failAt, {
            sample: {
                operation: () => kind,
                recovered(size: number, cap: number) { recovered.push([size, cap]); },
                byte(value: number) { bytes.push(value); },
            },
        });
        assert.equal(result.live.size, 0);
        return { status: result.result, requests: result.requests, bytes, recovered };
    }

    // 最後の 2 例は ASCII 制限と i32 の下位 8 ビット。U+3042 の下位 8 ビットは 0x42 である。
    for (const [kind, text] of ["A", "¢", "あ", "💯", "A", "B"].entries()) {
        const expected = [42, ...Buffer.from(text, "utf8")];
        for (let capacity = 1; capacity <= expected.length; ++capacity) {
            const label = "操作 " + kind + "、空き " + (capacity - 1) + " バイト";
            const complete = run(kind, capacity, 0);
            assert.equal(complete.status, 0, label);
            assert.deepEqual(complete.recovered, [], label);
            assert.deepEqual(complete.bytes, expected, label);
            if (capacity === expected.length) {
                assert.deepEqual(complete.requests, [capacity], label);
                continue;
            }
            const failed = run(kind, capacity, 2);
            assert.equal(failed.status, 1, label);
            assert.deepEqual(failed.recovered, [[1, capacity]], label);
            assert.deepEqual(failed.bytes, expected, label);
            assert.ok(complete.requests[1] >= expected.length, label);
            assert.deepEqual(failed.requests.slice(0, 3), [capacity, complete.requests[1], complete.requests[1]], label);
        }
    }

    // 空き容量が 0 でも、非 ASCII 文字の拒否には再確保を要しない。
    const rejected = run(6, 1, 2);
    assert.equal(rejected.status, 2);
    assert.deepEqual(rejected.requests, [1]);
    assert.deepEqual(rejected.recovered, [[1, 1]]);
    assert.deepEqual(rejected.bytes, [42]);
});

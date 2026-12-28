#!/usr/bin/env node
// 借用したバイト列の一部を追記し、同じ入力の先頭をもう一度追記してから両方の内容を調べる。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

// NUL、不正な先頭バイト、単独の継続バイト、3 バイトの UTF-8 文字を含む。
const input = [65, 0, 255, 128, 226, 130, 172, 10];
const fill = input.map((byte, i) => `            let b${i + 1} unwrap_ok push b${i} ${byte}`).join("\n");
const source = String.raw`#entry main
#target core
#no_prelude
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
#extern "sample" "arg" fn arg %fn i32 i32
#extern "sample" "recovered" fn recovered %impure fn i32 impure fn i32 unit
#extern "sample" "byte" fn send %impure fn i32 impure fn i32 unit

fn make_input %fn void ByteBuf \void:
    if eq arg 0 0:
        then: empty
        else:
            let b0 unwrap_ok byte_builder_with_capacity ${input.length}
${fill}
            unwrap_ok finish b${input.length}

fn collect %impure fn i32 impure fn &ByteBuf unit \which\bytes:
    let mut i 0
    while lt i len bytes:
        do:
            send which unwrap byte_at bytes i
            set i add i 1

fn append_again_and_collect %impure fn ByteBuilder impure fn &ByteBuf unit \builder\bytes:
    let again unwrap_ok push_slice builder bytes 0 arg 3
    let output unwrap_ok finish again
    collect 0 &output
    free output

fn append %impure fn ByteBuilder impure fn &ByteBuf impure fn i32 impure fn i32 i32 \builder\bytes\start\end:
    match push_slice builder bytes start end:
        Result::Ok next:
            append_again_and_collect next bytes
            0
        Result::Err error:
            let reason error_kind &error
            let original byte_builder_error_builder error
            recovered len &original cap &original
            match reason:
                StdErrorKind::InvalidOperation:
                    append_again_and_collect original bytes
                    1
                StdErrorKind::OutOfMemory:
                    let retry unwrap_ok push_slice original bytes start end
                    append_again_and_collect retry bytes
                    2
                _:
                    free original
                    -1

fn main %impure fn i32 i32 \capacity:
    let bytes make_input
    let buffer unwrap_ok byte_builder_with_capacity capacity
    let prefix unwrap_ok push buffer 42
    let status append prefix &bytes arg 1 arg 2
    collect 1 &bytes
    free bytes
    status
`;

test("借用した ByteBuf の半開区間を追記し、不正な区間や確保失敗の後も元の値を再利用できる", () => {
    const root = path.resolve(__dirname, "..", "stdlib");
    const module = compile(source, { ...loadStdlibVfsFromFs(root), ...allocatorFiles() });
    function run(bytes: number[], start: number, end: number, repeat: number, capacity: number, failAt = 0) {
        const parameters = [bytes.length, start, end, repeat];
        const label = JSON.stringify({ size: bytes.length, start, end, repeat, capacity, failAt });
        const output: number[] = [], original: number[] = [], recovered: number[][] = [];
        const result = observe(module, capacity, failAt, {
            sample: {
                arg(index: number) { return parameters[index]; },
                recovered(size: number, cap: number) { recovered.push([size, cap]); },
                byte(which: number, value: number) { (which === 0 ? output : original).push(value); },
            },
        });
        const valid = 0 <= start && start <= end && end <= bytes.length;
        const slice = valid ? bytes.slice(start, end) : [];
        assert.equal(result.result, valid ? (failAt ? 2 : 0) : 1, label);
        assert.deepEqual(recovered, valid && !failAt ? [] : [[1, capacity]], label);
        assert.deepEqual(output, [42, ...slice, ...bytes.slice(0, repeat)], label);
        assert.deepEqual(original, bytes, label);
        assert.equal(result.live.size, 0, label);
        assert.equal(result.frees, result.requests.length - Number(failAt !== 0), label);
        return result.requests;
    }

    // 正常時も範囲エラーの回復後も容量をちょうど使い切り、途中の複製や再確保を検出する。
    for (const bytes of [[], input]) {
        const n = bytes.length;
        const limits = [-2147483648, -1, ...Array.from({ length: n + 2 }, (_, i) => i), 2147483647];
        for (const start of limits) {
            for (const end of limits) {
                const count = 0 <= start && start <= end && end <= n ? end - start : 0;
                const capacity = 1 + count + n;
                const requests = run(bytes, start, end, n, capacity);
                assert.deepEqual(requests, n === 0 ? [capacity] : [n, capacity], JSON.stringify({ n, start, end }));
            }
        }
    }

    // 満杯のビルダーにも空区間は追記できる。末尾を含む各境界で確保要求が増えないことを確認する。
    for (let i = 0; i <= input.length; ++i) {
        assert.deepEqual(run(input, i, i, 0, 1), [input.length, 1]);
    }

    // 先頭の 2 回は入力と出力の初期確保である。再試行では失敗した要求だけが 1 回増える。
    for (const [start, end] of [[0, 1], [2, 7], [0, input.length]]) {
        for (let capacity = 1; capacity <= end - start; ++capacity) {
            const normal = run(input, start, end, 1, capacity);
            const retried = run(input, start, end, 1, capacity, 3);
            assert.ok(normal[2] >= 1 + end - start);
            assert.deepEqual(retried, [input.length, capacity, normal[2], ...normal.slice(2)]);
        }
    }
});

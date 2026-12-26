// 複製範囲の検査、確保と解放をライブラリの境界で観測する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const imports = String.raw`#entry main
#target core
#import "alloc/io/bytebuf" as bytes
#import "alloc/diag/error" as *
#import "core/traits/eq" as *
#import "core/result" as *
`;

test("文字境界と長さの確認を確保に先行させ、比較した値を再利用できる", () => {
    const module = compile(imports + String.raw`
fn main %fn i32 i32 \start:
    match bytes::from_str_range "Aあ𠮷B" start 8:
        Result::Err e:
            match e:
                StdErrorKind::InvalidUtf8: -1
                StdErrorKind::IndexOutOfBounds: -2
                StdErrorKind::OutOfMemory: -3
                _: -4
        Result::Ok buf:
            let n bytes::io_bytebuf_len &buf
            let same bytes::eq &buf &buf
            let correct if eq n 0 (bytes::eq &buf "") (bytes::eq &buf "あ𠮷")
            let size bytes::io_bytebuf_len &buf
            bytes::io_bytebuf_free buf
            if same (if correct size -5) -6
`, {
        ...allocatorFiles(),
        "/stdlib/alloc/io/bytebuf.nepl": fs.readFileSync(path.join(__dirname, "../stdlib/alloc/io/bytebuf.nepl"), "utf8"),
    });
    for (const [input, fail, result, allocations] of [
        [1, 0, 7, 1], [1, 1, -3, 1], [8, 0, 0, 0], [2, 0, -1, 0],
        [5, 0, -1, 0], [-1, 0, -2, 0], [9, 0, -2, 0], [2147483647, 0, -2, 0],
    ] as const) {
        const run = observe(module, input, fail);
        const context = "start=" + input + " fail=" + fail;
        assert.equal(run.result, result, context);
        assert.equal(run.requests.length, allocations, context);
        assert.equal(run.frees, fail ? 0 : allocations, context);
        assert.equal(run.live.size, 0, context);
    }
});

test("UTF-8 の検証失敗と文字列の確保失敗でも、変換に渡した領域を一度だけ解放する", () => {
    const module = compile(imports + String.raw`
#import "core/mem" as *
fn main %impure fn i32 i32 \byte:
    match bytes::io_bytebuf_alloc_region 1:
        Result::Err _:
            -1
        Result::Ok region:
            match store_u8 (region_ptr &region) byte:
                Result::Err _:
                    let _ dealloc_region<u8> region
                    -2
                Result::Ok _:
                    match bytes::from_utf8 (bytes::io_bytebuf_finish_region region 1):
                        Result::Err error:
                            match error:
                                StdErrorKind::InvalidUtf8: -3
                                StdErrorKind::OutOfMemory: -4
                                _: -5
                        Result::Ok text:
                            if eq text "A" 1 0
`, {
        ...allocatorFiles(),
        "/stdlib/alloc/io/bytebuf.nepl": fs.readFileSync(path.join(__dirname, "../stdlib/alloc/io/bytebuf.nepl"), "utf8"),
    });
    for (const [byte, failAt, expected, allocations] of [
        [0x41, 1, -1, 1], [0x41, 2, -4, 2], [0x41, 0, 1, 2],
        [0x80, 0, -3, 1], [0xc2, 0, -3, 1], [0xff, 0, -3, 1],
    ] as const) {
        const run = observe(module, byte, failAt);
        const context = `byte=${byte} fail=${failAt}`;
        assert.equal(run.result, expected, context);
        assert.equal(run.requests.length, allocations, context);
        assert.equal(run.frees, failAt === 1 ? 0 : 1, context);
        assert.equal(run.live.size, expected === 1 ? 1 : 0, context);
    }
});

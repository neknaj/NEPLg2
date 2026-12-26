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

// 実際の線形メモリの管理領域と、拡張時に要求するページ数を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const entry = String.raw`#entry main
#target core
#import "core/mem/allocator" as allocator
fn main %impure fn i32 i32 \size:
    allocator::try_block size
`;
const file = "stdlib/core/mem/allocator.nepl";
const allocator = fs.readFileSync(path.resolve(__dirname, "..", file), "utf8").replaceAll("\r\n", "\n") + String.raw`
pub fn try_block %impure fn i32 i32 \size:
    let ptr alloc_raw size
    if gt ptr 0:
        then:
            dealloc_raw ptr size
            1
        else 0
`;

function instance(module: WebAssembly.Module, heap: number, imports: WebAssembly.Imports = {}) {
    const { memory, main } = new WebAssembly.Instance(module, imports).exports;
    const mem = memory as WebAssembly.Memory;
    const view = () => new DataView(mem.buffer);
    view().setInt32(0, heap, true);
    return { view, allocate: main as (size: number) => number };
}

test("計測では比較対象のアロケータを使い、欠落時は別の版を読み込まずに停止する", () => {
    const bundled = { ["/" + file]: allocator };
    const module = compile(entry, allocatorFiles(bundled));
    const trace = observe(module, 8);
    assert.equal(trace.result, 1);
    assert.deepEqual(trace.requests, [8]);
    assert.equal(trace.frees, 1);
    assert.equal(trace.live.size, 0);
    assert.equal(bundled["/" + file], allocator);
    assert.throws(() => allocatorFiles({}), /allocator\.nepl/);
});

test("ヒープ終端がページ境界に一致する場合と、それを越える場合を区別する", () => {
    const module = compile(entry, { ["/" + file]: allocator });
    for (const [heap, size, start, end] of [
        [0, 1, 8, 24], [7, 8, 8, 24], [9, 9, 16, 40],
        [65520, 1, 65520, 65536], [65521, 1, 65528, 65544],
        [65520, 65544, 65520, 131072], [65520, 65545, 65520, 131080],
    ]) {
        const { view, allocate } = instance(module, heap);
        const initial = view().byteLength;
        assert.equal(allocate(size), 1);
        assert.equal(view().getInt32(4, true), start);
        assert.equal(view().getInt32(0, true), end);
        assert.equal(view().getInt32(start, true), end - start);
        assert.equal(view().byteLength, Math.max(initial, Math.ceil(end / 65536) * 65536));
    }
});

test("上限超過と拡張失敗でヒープの先頭と空き領域を更新しない", () => {
    const growth = "mem_grow sub required_pages current_pages";
    assert.equal(allocator.split(growth).length, 2);
    const measured = allocator.replace("fn extension_start ", '#extern "test" "grow" fn observe_growth %fn i32 i32\nfn extension_start ')
        .replace(growth, "mem_grow observe_growth sub required_pages current_pages");
    const module = compile(entry, { ["/" + file]: measured });
    const limit = 2147483640;
    for (const [heap, size, expectedEnd] of [
        [8, -1, 0], [8, 0, 0], [8, 2147483647, 0], [8, 2147483632, 0],
        [8, 2147483625, 0], [8, 2147483624, limit],
        [-1, 1, 0], [2147483647, 1, 0], [limit, 1, 0],
        [limit - 15, 1, 0], [limit - 16, 1, limit], [65528, 8, 65544],
    ]) {
        const requests: number[] = [];
        const { view, allocate } = instance(module, heap, {
            test: { grow(pages: number) { requests.push(pages); return -1; } },
        });
        const initial = view().byteLength;
        const before = Buffer.from(new Uint8Array(view().buffer));
        assert.equal(allocate(size), 0);
        const extra = Math.ceil(expectedEnd / 65536) - initial / 65536;
        assert.deepEqual(requests, extra > 0 ? [extra] : []);
        assert.deepEqual(Buffer.from(view().buffer), before);
    }
});

test("分割できない端数を含む再利用を繰り返しても、解放中の確保とヒープの伸長が生じない", () => {
    const files = allocatorFiles();
    files["/" + file] += String.raw`
pub fn reuse_blocks %impure fn i32 i32 \count:
    let start load_i32 0
    let mut i 0
    while lt i count:
        do:
            let first alloc_raw 32
            dealloc_raw first 32
            let second alloc_raw 24
            dealloc_raw second 24
            set i add i 1
    let origin if lt start 8 8 start
    sub load_i32 0 align8 origin
`;
    const module = compile(entry.replace("allocator::try_block", "allocator::reuse_blocks"), files);
    for (const count of [1, 2, 1024]) {
        const trace = observe(module, count);
        assert.equal(trace.result, 40);
        assert.equal(trace.frees, count * 2);
        assert.equal(trace.requests.length, count * 2);
        assert.equal(trace.live.size, 0);
        assert.equal(trace.aggregateBytes, 0);
    }
});

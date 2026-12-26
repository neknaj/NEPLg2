// テスト用の仮想ファイル内だけでアロケータの要求、成功、解放を観測する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");

function allocatorFiles() {
    const file = "stdlib/core/mem/allocator.nepl";
    let source = fs.readFileSync(path.join(__dirname, "..", file), "utf8").replaceAll("\r\n", "\n");
    function replaceOnce(before: string, after: string) {
        assert.equal(source.split(before).length, 2, "計測位置を一意に特定できない " + before);
        source = source.replace(before, after);
    }

    // コンパイラの集成型用の要求には印を付け、失敗を注入する対象から除く。
    replaceOnce(
        "pub fn __nepl_rt_alloc %fn i32 i32 \\size:\n    alloc_raw size",
        "pub fn __nepl_rt_alloc %fn i32 i32 \\size:\n    alloc_raw probe_aggregate size",
    );
    replaceOnce("pub fn alloc_raw %fn i32 i32 \\size:", String.raw`#extern "probe" "aggregate" fn probe_aggregate %fn i32 i32
#extern "probe" "request" fn probe_request %fn i32 i32
#extern "probe" "allocated" fn probe_allocated %fn i32 fn i32 unit
#extern "probe" "free" fn probe_free %fn i32 fn i32 unit

pub fn alloc_raw %fn i32 i32 \request:
    let size probe_request request`);
    replaceOnce("                    found\n", "                    probe_allocated found size\n                    found\n");
    replaceOnce("                                    add start header\n",
        "                                    probe_allocated (add start header) size\n                                    add start header\n");
    const dealloc = "pub fn dealloc_raw %fn i32 fn i32 unit \\ptr\\size:";
    replaceOnce(dealloc, dealloc + "\n    probe_free ptr size");
    return { ["/" + file]: source };
}

// failAt はライブラリからの確保要求の通し番号で、0 のときは全要求を通す。
// アドレスの再利用と再確保に伴う旧領域の解放を別々に検査する。
function observe(module: WebAssembly.Module, input: number, failAt = 0, imports: WebAssembly.Imports = {}) {
    const requests: number[] = [];
    const live = new Map<number, number>();
    let aggregate = false;
    let currentAggregate = false;
    let aggregateBytes = 0;
    let frees = 0;
    const { main, memory } = new WebAssembly.Instance(module, {
        ...imports,
        probe: {
            aggregate(n: number) {
                aggregate = true;
                return n;
            },
            request(n: number) {
                currentAggregate = aggregate;
                aggregate = false;
                if (currentAggregate) {
                    aggregateBytes += n;
                    return n;
                }
                requests.push(n);
                return requests.length === failAt ? 0 : n;
            },
            allocated(ptr: number, n: number) {
                assert.ok(ptr > 0 && n > 0);
                assert.ok(!live.has(ptr), "使用中の領域に再び割り当てた");
                if (!currentAggregate) live.set(ptr, n);
            },
            free(ptr: number, n: number) {
                if (ptr <= 0) return;
                assert.equal(live.get(ptr), n, "解放する領域のアドレスと長さが一致しない");
                live.delete(ptr);
                frees++;
            },
        },
    }).exports;
    assert.ok(memory instanceof WebAssembly.Memory && typeof main === "function");
    const result: number = main(input);
    return { result, memory, requests, live, frees, aggregateBytes };
}

const probe = { allocatorFiles, observe };
export type AllocatorProbe = typeof probe;
module.exports = probe;

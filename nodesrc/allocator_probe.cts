// テスト用の仮想ファイル内だけでアロケータの要求、成功、解放を観測する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");

// 比較対象の標準ライブラリを指定した場合、その版のアロケータだけに計測を挿入する。
function allocatorFiles(stdlib?: Readonly<Record<string, string>>) {
    const file = "stdlib/core/mem/allocator.nepl";
    const original = stdlib === undefined ? fs.readFileSync(path.join(__dirname, "..", file), "utf8") : stdlib["/" + file];
    assert.equal(typeof original, "string", "指定された標準ライブラリに " + file + " がない");
    let source = original.replaceAll("\r\n", "\n");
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
    // ページ拡張の検査によって分岐の深さが異なるため、返値の行と同じ字下げを使う。
    for (const value of ["found", "add start header"]) {
        const lines = source.split("\n").filter(line => line.trim() === value);
        assert.equal(lines.length, 1, "割り当てたアドレスを返す位置を一意に特定できない " + value);
        const [line] = lines;
        const indent = line.slice(0, line.indexOf(value));
        replaceOnce("\n" + line + "\n", "\n" + indent + "probe_allocated " + value + " size\n" + line + "\n");
    }
    const dealloc = "pub fn dealloc_raw %fn i32 fn i32 unit \\ptr\\size:";
    replaceOnce(dealloc, dealloc + "\n    probe_free ptr size");
    return { ["/" + file]: source };
}

// failAt はライブラリからの確保要求の通し番号で、0 のときは全要求を通す。
// アドレスの再利用と再確保に伴う旧領域の解放を別々に検査する。
// WASI のホスト関数には main の実行前に同じインスタンスの線形メモリを渡す。
function observe(
    module: WebAssembly.Module, input: number, failAt = 0, imports: WebAssembly.Imports = {},
    attachMemory?: (memory: WebAssembly.Memory) => void,
) {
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
    attachMemory?.(memory);
    const result: number = main(input);
    return { result, memory, requests, live, frees, aggregateBytes };
}

const probe = { allocatorFiles, observe };
export type AllocatorProbe = typeof probe;
module.exports = probe;

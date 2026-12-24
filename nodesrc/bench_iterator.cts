// 同じ入力の生成、変換、集計、解放を含む main を測定する。
// WebAssembly のインスタンスは各試行で作成し、線形メモリの初期容量をそろえる。
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { loadCompilerFromDist } = require("./compiler_loader.js");

type Program = {
    name: string;
    bytes: number;
    run: (n: number) => { ms: number; initialKiB: number; finalKiB: number };
};

function sources() {
    const file = path.join(__dirname, "../tests/compiler/iterator_pipeline.n.md");
    const text = fs.readFileSync(file, "utf8").replaceAll("\r\n", "\n");
    const match = text.match(/^```neplg2\n([\s\S]*?)^```$/m);
    assert.ok(match, "遅延変換の試作が見つからない。");
    const code = match[1];
    const start = code.indexOf("struct Yielded");
    const helpers = code.indexOf("fn double ");
    const main = code.indexOf("fn main ");
    assert.ok(0 < start && start < helpers && helpers < main, "試作中の型、変換関数、main の順序を確認する。");
    const common = code.slice(0, start) + code.slice(helpers, main);
    const entry = String.raw`fn main %impure fn i32 i32 \n:
    let xs %Vec i32 unwrap_ok filled n 2
`;
    const done = "    total\n";
    return {
        fold: common + String.raw`fn accumulate %fn i32 fn i32 i32 \acc\x:
    let y double x
    if over_two y sum acc y acc

` + entry + `    let total fold &xs 0 @accumulate
    free xs
` + done,
        vec: common + entry + `    let ys %Vec i32 unwrap_ok map xs @double
    let zs %Vec i32 unwrap_ok filter ys @over_two
    let total fold &zs 0 @sum
    free zs
` + done,
        iter: code.slice(0, main) + entry + `    let total %i32:
        iter &xs
        |> map @double
        |> filter @over_two
        |> fold 0 @sum
    free xs
` + done,
    };
}

function program(name: string, bytes: Uint8Array<ArrayBuffer>): Program {
    const wasm = new WebAssembly.Module(bytes);
    return {
        name,
        bytes: bytes.length,
        run(n) {
            const { memory, main } = new WebAssembly.Instance(wasm, {}).exports;
            assert.ok(memory instanceof WebAssembly.Memory && typeof main === "function");
            const initialKiB = memory.buffer.byteLength / 1024;
            const start = performance.now();
            const total = main(n);
            const ms = performance.now() - start;
            assert.equal(total, 4 * n, name + "(" + n + ")");
            return { ms, initialKiB, finalKiB: memory.buffer.byteLength / 1024 };
        },
    };
}

function measure(programs: Program[], n: number) {
    const samples = programs.map(() => [] as ReturnType<Program["run"]>[]);
    // 実行順を巡回させ、各方式で先頭、中間、末尾の試行数を等しくする。
    for (let round = 0; round < 18; round++) {
        for (let i = 0; i < programs.length; i++) {
            const index = (i + round) % programs.length;
            const sample = programs[index].run(n);
            if (round >= 3) samples[index].push(sample);
        }
    }
    return programs.map(({ name, bytes }, i) => {
        const runs = samples[i].sort((a, b) => a.ms - b.ms);
        const { initialKiB, finalKiB } = runs[0];
        assert.ok(runs.every(r => r.initialKiB === initialKiB && r.finalKiB === finalKiB));
        return {
            name, n, bytes, initialKiB, finalKiB, samples: runs.length,
            minMs: runs[0].ms, medianMs: runs[Math.floor(runs.length / 2)].ms,
            maxMs: runs[runs.length - 1].ms,
        };
    });
}

// コンパイラに渡す仮想ファイルだけに計数用の恒等関数を挿入する。
// 時間の測定に使用するモジュールには計数処理を含めない。
function allocatorProbe() {
    const file = "stdlib/core/mem/allocator.nepl";
    const allocator = fs.readFileSync(path.join(__dirname, "..", file), "utf8").replaceAll("\r\n", "\n");
    const signature = "pub fn alloc_raw %fn i32 i32 \\size:";
    assert.ok(allocator.includes(signature), "alloc_raw のシグネチャを確認する。");
    const replacement = [
        '#extern "probe" "size" fn observe_size %fn i32 i32',
        "",
        "pub fn alloc_raw %fn i32 i32 \\request:",
        "    let size observe_size request",
    ].join("\n");
    return { ["/" + file]: allocator.replace(signature, replacement) };
}

function allocationCounts(name: string, bytes: Uint8Array<ArrayBuffer>, sizes: number[]) {
    const wasm = new WebAssembly.Module(bytes);
    assert.ok(WebAssembly.Module.imports(wasm).some(i => i.module === "probe" && i.name === "size"));
    return sizes.map(n => {
        let calls = 0;
        let requestedBytes = 0;
        function size(value: number) {
            calls++;
            requestedBytes += value;
            return value;
        }
        const { main, memory } = new WebAssembly.Instance(wasm, { probe: { size } }).exports;
        assert.ok(memory instanceof WebAssembly.Memory && typeof main === "function");
        assert.equal(main(n), 4 * n);
        assert.ok(calls > 0, name + " で計数処理を通過しなかった。");
        return { name, n, calls, requestedBytes, finalKiB: memory.buffer.byteLength / 1024 };
    });
}

async function benchmark() {
    const dist = process.argv[2] ?? process.env.NEPL_DIST ?? path.join(__dirname, "../dist");
    const { api } = await loadCompilerFromDist(path.resolve(dist));
    const inputs = Object.entries(sources());
    function compile(source: string, vfs: Record<string, string>) {
        const session = new api.CompilerSession();
        try {
            return session.compile_source_with_vfs_and_profile("/virtual/entry.nepl", source, vfs, "release");
        } finally {
            session.free();
        }
    }
    const programs = inputs.map(([name, src]) => program(name, compile(src, {})));
    for (const p of programs) {
        for (let i = 0; i < 4; i++) p.run(100);
    }
    const sizes = [0, 16, 128, 512, 1024, 2048, 4096];
    const measurements = sizes.flatMap(n => measure(programs, n));
    const vfs = allocatorProbe();
    const allocations = inputs.flatMap(([name, src]) => allocationCounts(name, compile(src, vfs), sizes));
    for (const { name, n, finalKiB } of allocations) {
        assert.equal(finalKiB, measurements.find(r => r.name === name && r.n === n)?.finalKiB);
    }
    console.log(JSON.stringify({ node: process.version, v8: process.versions.v8, measurements, allocations }, null, 2));
}

benchmark().catch(e => {
    console.error(e);
    process.exitCode = 1;
});

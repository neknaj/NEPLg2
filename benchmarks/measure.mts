import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { performance } from "node:perf_hooks";

// すべての版を同じ実行環境で比較し、関数呼び出し以外の処理は計時区間から除く。
type Invocation = { run: () => number, memory?: WebAssembly.Memory };
type Entry = { name: string, acquire: () => Invocation, bytes: number };
type Sample = {
    name: string, phase: string, round: number, ms: number, result: number,
    initialMemoryBytes?: number, finalMemoryBytes?: number,
};

async function prepare(file: string, freshInstance: boolean): Promise<Entry> {
    const data = readFileSync(file);
    if (file.endsWith(".mjs")) {
        assert.ok(!freshInstance, "--fresh-instance requires Wasm files");
        const mod = await import(pathToFileURL(resolve(file)).href);
        assert.equal(typeof mod.run, "function");
        return { name: file, acquire: () => mod, bytes: data.length };
    }
    const mod = new WebAssembly.Module(data);
    assert.deepEqual(WebAssembly.Module.imports(mod), [], file);
    function instantiate(): Invocation {
        const exports = new WebAssembly.Instance(mod, {}).exports;
        const run = exports.nepl_test_main ?? exports.run ?? exports.main;
        assert.equal(typeof run, "function", file);
        const memory = exports.memory;
        if (freshInstance) assert.ok(memory instanceof WebAssembly.Memory, file + " must export memory");
        return { run: run as () => number, memory: memory instanceof WebAssembly.Memory ? memory : undefined };
    }
    if (freshInstance) return { name: file, acquire: instantiate, bytes: data.length };
    const shared = instantiate();
    return { name: file, acquire: () => shared, bytes: data.length };
}

const [destination, expectedText, roundsText, ...files] = process.argv.slice(2);
const freshInstance = files[0] === "--fresh-instance";
if (freshInstance) files.shift();
const expected = Number(expectedText);
const rounds = Number(roundsText);
assert.ok(files.length > 0 && new Set(files).size === files.length);
assert.ok(Number.isSafeInteger(expected));
assert.ok(Number.isSafeInteger(rounds) && rounds > 0);
const entries: Entry[] = [];
for (const file of files) entries.push(await prepare(file, freshInstance));
const samples: Sample[] = [];
const start = new Date();
const warmup = Number(process.env.NEPL_BENCH_WARMUP ?? 2);
assert.ok(Number.isSafeInteger(warmup) && warmup >= 0);
for (let round = -1 - warmup; round < rounds; ++round) {
    const phase = round === -1 - warmup ? "first" : round < 0 ? "warmup" : "repeat";
    // 各版が最初と最後になる回数を均等にする。版数の倍数で一巡する。
    for (let offset = 0; offset < entries.length; ++offset) {
        const { name, acquire } = entries[(Math.max(round, 0) + offset) % entries.length];
        const { run, memory } = acquire();
        const initialMemoryBytes = memory?.buffer.byteLength;
        const t = performance.now();
        const result = run();
        const ms = performance.now() - t;
        // 線形メモリは実行中に縮小しない。終了時の容量が最大容量であり、使用中のヒープの総量は含意しない。
        const finalMemoryBytes = memory?.buffer.byteLength;
        assert.equal(result, expected, name);
        samples.push({ name, phase, round, ms, result, initialMemoryBytes, finalMemoryBytes });
    }
}
const end = new Date();
const summary = entries.map(({ name, bytes }) => {
    const group = samples.filter(s => s.name === name);
    const times = group.filter(s => s.phase === "repeat").map(s => s.ms).sort((a,b) => a-b);
    const median = (times[Math.floor((times.length - 1) / 2)] + times[Math.floor(times.length / 2)]) / 2;
    const maxMemoryBytes = group[0].finalMemoryBytes === undefined ? undefined
        : Math.max(...group.map(s => s.finalMemoryBytes!));
    const maxGrowthBytes = group[0].finalMemoryBytes === undefined ? undefined
        : Math.max(...group.map(s => s.finalMemoryBytes! - s.initialMemoryBytes!));
    return { name, bytes, first: group[0].ms, min: times[0], median, max: times.at(-1), maxMemoryBytes, maxGrowthBytes };
});
writeFileSync(destination, JSON.stringify({
    start, end, node: process.versions.node, v8: process.versions.v8,
    arch: process.arch, platform: process.platform, expected, rounds, warmup, freshInstance, summary, samples
}, null, 2) + "\n");
console.log(start, end, expected, samples.length);
for (const row of summary) console.log(row.name, row.bytes, row.first.toFixed(3), row.min.toFixed(3), row.median.toFixed(3), row.max!.toFixed(3));

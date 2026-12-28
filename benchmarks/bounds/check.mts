// 同一の実行時引数を各 Wasm に与え、期待値を閉形式で独立に求める。
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const files = process.argv.slice(2);
assert.ok(files.length > 0, "node benchmarks/bounds/check.mts <program.wasm> ...");

const min = -2147483648;
const max = 2147483647;
type Input = [mode: number, length: number, index: number, expected: number];
const inputs: Input[] = [
    [-1, 4, 0, -2], [2, 4, 0, -2], [min, 1, 0, -2], [max, 1, 0, -2],
    [0, -1, 0, -2], [1, 4097, 0, -2], [1, min, 0, -2], [0, max, 0, -2],
];

for (const n of [0, 1, 2, 3, 4, 7, 8, 15, 16, 17, 31, 32, 33, 127, 256, 257, 4095, 4096]) {
    const sum = 17 * n * (n - 1) / 2 + 3 * n;
    inputs.push([0, n, min, sum], [0, n, max, sum]);
    // ±2^30 は i32 のバイトオフセットに換算すると下位 32 ビットが 0 となる。
    const indices = new Set([min, -1073741824, -1, 0, n >>> 1, n - 1, n, n + 1, 1073741824, max]);
    if (n <= 32) for (let i = 0; i < n; ++i) indices.add(i);
    for (const i of indices) inputs.push([1, n, i, i >= 0 && i < n ? 17 * i + 3 : -1]);
}

for (const file of files) {
    const module = new WebAssembly.Module(readFileSync(file));
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const api = new WebAssembly.Instance(module).exports;
    if (typeof api._initialize === "function") api._initialize();
    const run = api.run ?? api.main;
    assert.ok(typeof run === "function", file);
    assert.equal(run.length, 3, file);
    for (const [mode, length, index, expected] of inputs) {
        assert.equal(run(mode, length, index), expected, `${file} mode=${mode} length=${length} index=${index}`);
    }
    console.log(JSON.stringify({ file, checked: inputs.length }));
}

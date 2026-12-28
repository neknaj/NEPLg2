// 生成物ごとに新しいプロセスを使い、コンパイラの実行と分離する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const { programs }: import("./inputs.cts").Examples = require("./inputs.cts");
type Program = import("./inputs.cts").Program;
type Workload = import("./inputs.cts").Workload;
type Main = (x: number) => number;

function resolution() {
    let tick = Infinity;
    let last = process.hrtime.bigint();
    for (let i = 0; i < 1024; ++i) {
        const now = process.hrtime.bigint();
        if (now > last) tick = Math.min(tick, Number(now - last));
        last = now;
    }
    assert.ok(Number.isFinite(tick));
    return tick;
}

// 値の列を一巡する単位で反復数を揃える。計時中の処理を呼び出しと加算に限定する。
function batch(main: Main, program: Program, cycles: number) {
    const inputs = program.inputs;
    let sum = 0;
    const start = process.hrtime.bigint();
    for (let i = 0; i < cycles; ++i) {
        for (let j = 0; j < inputs.length; ++j) sum = (sum + main(inputs[j])) | 0;
    }
    const ns = Number(process.hrtime.bigint() - start);
    assert.equal(sum, Math.imul(cycles, program.expected.reduce((a, b) => a + b, 0)));
    const calls = cycles * inputs.length;
    return { calls, ns, ns_per_call: ns / calls, checksum: sum };
}

function execute(bytes: Uint8Array<ArrayBuffer>, program: Program, targetMs: number, cycles: number, batches: number) {
    const tick_ns = resolution();
    const start = performance.now();
    const module = new WebAssembly.Module(bytes);
    const ready = performance.now();
    const { main } = new WebAssembly.Instance(module).exports as { main: Main };
    const loaded = performance.now();
    const first = process.hrtime.bigint();
    const result = main(program.inputs[0]);
    const first_ns = Number(process.hrtime.bigint() - first);
    assert.equal(result, program.expected[0]);
    assert.equal(main.length, 1);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const values = program.inputs.map(x => main(x));
    assert.deepEqual(values, program.expected);
    assert.deepEqual([main(0), main(1)], program.boundary);
    const target_ns = Math.max(targetMs * 1e6, tick_ns * 10000);
    // 校正時は短いバッチから開始する。本試行では両生成物を同一回数だけ予備実行する。
    const warmup = [];
    if (!cycles) {
        cycles = 1;
        for (;;) {
            const sample = batch(main, program, cycles);
            warmup.push(sample);
            if (sample.ns >= target_ns) break;
            cycles *= 2;
            assert.ok(cycles <= 2 ** 27, "バッチの計時に必要な反復数が上限を超えた。");
        }
    }
    for (let i = 0; i < 3; ++i) warmup.push(batch(main, program, cycles));
    const samples = Array.from({ length: batches }, () => batch(main, program, cycles));
    const fastest = Math.min(...warmup.slice(-3).map(s => s.ns));
    const suggested_cycles = Math.ceil(cycles * target_ns / fastest);
    return {
        tick_ns, target_ns, module_ms: ready - start, instance_ms: loaded - ready, first_ns, values,
        cycles, suggested_cycles, warmup, samples,
        exports: WebAssembly.Module.exports(module),
    };
}

if (require.main === module) {
    const [file, name, target, cycles, batches] = process.argv.slice(2);
    const result = execute(fs.readFileSync(file), programs[name as Workload], Number(target), Number(cycles), Number(batches));
    process.stdout.write(JSON.stringify(result));
}

export type Execution = ReturnType<typeof execute>;
export type Engine = { execute: typeof execute };
module.exports = { execute };

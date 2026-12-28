#!/usr/bin/env node
// 各組の先行処理系を入れ替え、測定対象の子プロセスを直列に実行する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { createHash }: typeof import("node:crypto") = require("node:crypto");
const { execFileSync }: typeof import("node:child_process") = require("node:child_process");
const { programs, missing }: import("./inputs.cts").Examples = require("./inputs.cts");
const { pickCompilerPair } = require("../../nodesrc/compiler_loader.js");
type Backend = import("./compile.cts").Backend;
type Compilation = import("./compile.cts").Compilation;
type Bootstrap = import("./compile.cts").Bootstrap;
type Execution = import("./execute.cts").Execution;
type Workload = import("./inputs.cts").Workload;
type Pair<T> = Record<Backend, T>;

const [directory, web = "web/dist", supplied] = process.argv.slice(2);
assert.ok(directory, "node benchmarks/selfhost/run.cts <出力先> [web/dist] [neplc.wasm]");
const out = path.resolve(directory);
const rust = path.resolve(web);
const pair = pickCompilerPair(rust);
assert.ok(pair, "指定した配布先に Web 版コンパイラが存在しない。");
fs.mkdirSync(out, { recursive: true });
const selfhost = supplied ? path.resolve(supplied) : path.join(out, "neplc.wasm");
const compilers = { rust, selfhost };
const started = new Date().toISOString();

function setting(key: string, fallback: number) {
    const value = Number(process.env["NEPL_BENCH_" + key] ?? fallback);
    assert.ok(Number.isSafeInteger(value) && value > 0, key);
    return value;
}

const rounds = setting("ROUNDS", 4);
const repeats = setting("REPEATS", 2);
const batches = setting("BATCHES", 7);
const batch_ms = setting("BATCH_MS", 20);

function launch<T>(file: string, ...args: (number | string)[]): T {
    const data = execFileSync(process.execPath, [path.join(__dirname, file), ...args.map(String)], {
        windowsHide: true, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"],
    });
    return JSON.parse(data);
}

function identify(file: string) {
    const bytes = fs.readFileSync(file);
    return { file, bytes: bytes.length, sha256: createHash("sha256").update(bytes).digest("hex") };
}

function both<T>(order: Backend[], fn: (backend: Backend) => T): Pair<T> {
    const results = {} as Pair<T>;
    for (const backend of order) results[backend] = fn(backend);
    return results;
}

function distribution(values: number[]) {
    const sorted = values.toSorted((a, b) => a - b);
    const mid = Math.floor(sorted.length / 2);
    return {
        n: sorted.length, min: sorted[0], max: sorted[sorted.length - 1],
        median: (sorted[mid] + sorted[sorted.length - 1 - mid]) / 2,
    };
}

const bootstrap = supplied ? null : launch<Bootstrap>("compile.cts", "bootstrap", rust, selfhost);
const artifacts = { rust: identify(pair.wasmPath), bindings: identify(pair.jsPath), selfhost: identify(selfhost) };
const order: Backend[] = ["rust", "selfhost"];
const rejected = both(order, backend => launch<Compilation>("compile.cts", backend, compilers[backend], "-", "missing", 0));
assert.deepEqual(rejected.rust.location, rejected.selfhost.location);
assert.deepEqual(rejected.rust.location, missing.diagnostic);

function compare(name: Workload) {
    const files = both(order, backend => path.join(out, name + "-" + backend + ".wasm"));
    for (const backend of order) assert.notEqual(files[backend], selfhost, "入力に指定した CLI と出力のパスが一致する。");
    let reference: Pair<Buffer> | undefined;
    const builds = Array.from({ length: rounds }, (_, round) => {
        const sequence = round % 2 ? order.toReversed() : order;
        const build = both(sequence, backend =>
            launch<Compilation>("compile.cts", backend, compilers[backend], files[backend], name, repeats));
        assert.equal(build.rust.compiler, pair.wasmPath);
        const bytes = both(order, backend => fs.readFileSync(files[backend]));
        reference ??= bytes;
        for (const backend of order) {
            assert.equal(bytes[backend].length, build[backend].bytes);
            assert.ok(reference[backend].equals(bytes[backend]), "試行間で Wasm が異なる。");
        }
        return { sequence, build };
    });

    function execute(backend: Backend, cycles: number, count: number) {
        return launch<Execution>("execute.cts", files[backend], name, batch_ms, cycles, count);
    }

    // 高速な側でも目標時間を確保する。独立した校正プロセスの時間は本試行に算入しない。
    const calibration = both(order, backend => execute(backend, 0, 0));
    const cycles = Math.max(...order.map(backend => calibration[backend].suggested_cycles));
    assert.ok(Number.isSafeInteger(cycles) && cycles >= 1);
    const trials = builds.map(({ sequence, build }) => {
        const run = both(sequence, backend => execute(backend, cycles, batches));
        assert.deepEqual(run.rust.values, run.selfhost.values);
        assert.deepEqual(run.rust.values, programs[name].expected);
        return { sequence, build, run };
    });
    const summary = both(order, backend => {
        const builds = trials.map(t => t.build[backend]);
        const runs = trials.map(t => t.run[backend]);
        // 同一プロセスのバッチ数は独立な試行数に含めない。
        return {
            bytes: builds[0].bytes,
            compiler_load_ms: distribution(builds.map(c => c.load_ms)),
            first_setup_ms: distribution(builds.map(c => c.first.setup_ms)),
            first_input_ms: distribution(builds.map(c => c.first.input_ms)),
            first_compile_ms: distribution(builds.map(c => c.first.compiler_ms)),
            first_output_ms: distribution(builds.map(c => c.first.output_ms)),
            first_with_io_ms: distribution(builds.map(c => c.first.total_ms)),
            repeated_compile_ms: distribution(builds.map(c => distribution(c.repeated.map(s => s.compiler_ms)).median)),
            cached_compile_ms: backend === "rust" ? distribution(builds.map(c => c.cached!.compiler_ms)) : undefined,
            module_ms: distribution(runs.map(r => r.module_ms)),
            instance_ms: distribution(runs.map(r => r.instance_ms)),
            first_call_ns: distribution(runs.map(r => r.first_ns)),
            steady_ns_per_call: distribution(runs.map(r => distribution(r.samples.map(s => s.ns_per_call)).median)),
            calls_per_batch: cycles * programs[name].inputs.length,
            min_batch_ticks: Math.min(...runs.flatMap(r => r.samples.map(s => s.ns / r.tick_ns))),
            min_batch_ms: Math.min(...runs.flatMap(r => r.samples.map(s => s.ns / 1e6))),
        };
    });
    const generated = both(order, backend => identify(files[backend]));
    return { summary, generated, same_bytes: reference!.rust.equals(reference!.selfhost), calibration, trials };
}

const cases = { fibonacci: compare("fibonacci"), squares: compare("squares"), identity: compare("identity") };
const summary = {
    fibonacci: cases.fibonacci.summary, squares: cases.squares.summary, identity: cases.identity.summary,
};
assert.deepEqual(identify(pair.wasmPath), artifacts.rust);
assert.deepEqual(identify(pair.jsPath), artifacts.bindings);
assert.deepEqual(identify(selfhost), artifacts.selfhost);
const report = {
    started, finished: new Date().toISOString(), platform: process.platform, arch: process.arch,
    node: process.version, v8: process.versions.v8, cpu: require("node:os").cpus()[0]?.model,
    rounds, repeats, batches, batch_ms, bootstrap, artifacts, programs, missing, rejected, cases,
    notes: [
        "Rust 版は標準ライブラリの同梱解析データと CompilerSession を使用する。",
        "セルフホスト版は純粋関数を共通 IR に変換する。組み込み算術演算を解決する範囲が Rust 版と異なる。",
        "再コンパイルのたびにセッションと CLI インスタンスを新規に作成する。Rust 版の生成物の再利用を別に測る。",
        "恒等関数の時間には呼び出しと集計の費用を含む。測定値からの差し引きは行わない。",
    ],
};
fs.writeFileSync(path.join(out, "report.json"), JSON.stringify(report, null, 2) + "\n");
console.log(JSON.stringify(summary, null, 2));

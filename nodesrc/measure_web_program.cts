// 過去の配布物と同じ手順で測定するため、各版に同梱された標準ライブラリを使う。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { execFileSync }: typeof import("node:child_process") = require("node:child_process");
const fs: typeof import("node:fs") = require("node:fs");
const { loadCompilerFromDist } = require("./compiler_loader.js");

const text = "AあB";
const ascii = 'abcd"\\\t\n'.repeat(128);

function program(imports: string[], body: string, expected: string | number) {
    const source = [
        "#entry main", "#target core", "#no_prelude",
        ...imports.map(name => '#import "' + name + '" as *'),
        "fn main %fn void " + (typeof expected === "string" ? "str" : "i32") + " \\void:",
        ...body.split("\n").map(line => "    " + line), "",
    ].join("\n");
    return { source, expected };
}

function cases(legacy: boolean) {
    const escape = legacy ? "json_escape" : "escape";
    return {
        add: program(["core/math/i32/arith"], "add 1 2", 3),
        loop: program(["core/math/i32", "core/traits/copy"], [
            "let mut i %i32 0", "let mut sum %i32 0", "while lt i 100000:",
            "    do:", "        set sum add sum i", "        set i add i 1", "sum",
        ].join("\n"), 4999950000 | 0),
        eq: program(["core/traits/eq"], "if eq_by_trait 7 7 1 0", 1),
        slice: program(["alloc/string"], 'len str_slice "' + text + '" 1 4', 3),
        json: program(["alloc/encoding/json/escape"], escape + " " + JSON.stringify(ascii),
            JSON.stringify(ascii).slice(1, -1)),
        dense: program(["alloc/encoding/json/escape"], escape + " " + JSON.stringify(ascii.slice(4, 8).repeat(256)),
            JSON.stringify(ascii.slice(4, 8).repeat(256)).slice(1, -1)),
        plain: program(["alloc/encoding/json/escape"], escape + ' "' + "a".repeat(1024) + '"', "a".repeat(1024)),
        utf8: program(["alloc/encoding/json/escape"], escape + ' "' + text + '"', text),
    };
}

function input(key: string, legacy: boolean) {
    const inputs = cases(legacy);
    assert.ok(Object.hasOwn(inputs, key), "unknown program " + key);
    return inputs[key as keyof typeof inputs];
}

type Stage = { stage: string; elapsed_ms: number };
type Build = { compile: number; stages: Stage[]; wasm: string };

async function compile(dist: string, legacy: boolean, key: string): Promise<Build> {
    const { source } = input(key, legacy);
    const { api } = await loadCompilerFromDist(path.resolve(dist));
    const session = new api.CompilerSession();
    const start = performance.now();
    const code: Uint8Array = session.compile_source_with_vfs_and_profile(
        "/virtual/entry.nepl", source, {}, "release",
    );
    const elapsed = performance.now() - start;
    const stages = JSON.parse(session.loader_cache_stats_json()).compile_stage_timings;
    return { compile: elapsed, stages, wasm: Buffer.from(code).toString("base64") };
}

function median(values: number[]) {
    const sorted = values.toSorted((x, y) => x - y);
    const mid = Math.floor(sorted.length / 2);
    return (sorted[mid] + sorted[sorted.length - 1 - mid]) / 2;
}

function distribution(values: number[]) {
    return { median: median(values), min: Math.min(...values), max: Math.max(...values) };
}

// インスタンスは呼び出しごとに作成し、モジュール内の確保済み領域を次の実行に持ち越さない。
function execute(code: Uint8Array<ArrayBuffer>, expected: string | number) {
    const begin = performance.now();
    const module = new WebAssembly.Module(code);
    const module_ms = performance.now() - begin;
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const runs: number[] = [];
    let memoryBytes = 0;
    for (let i = 0; i <= 256; i++) {
        const { memory, main } = new WebAssembly.Instance(module).exports;
        const before = performance.now();
        const value = (main as () => number)();
        runs.push(performance.now() - before);
        const buffer = (memory as WebAssembly.Memory).buffer;
        memoryBytes = buffer.byteLength;
        if (typeof expected === "string") {
            const length = new DataView(buffer).getUint32(value, true);
            const result = new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array(buffer, value + 4, length));
            assert.equal(result, expected);
        } else {
            assert.equal(value, expected);
        }
    }
    return {
        module_ms, first_ms: runs[0], memoryBytes,
        warmup: runs.slice(1, 129), samples: runs.slice(129),
    };
}

type Trial = Omit<Build, "wasm"> & ReturnType<typeof execute>;

function summarize(trials: Trial[]) {
    return {
        compile_ms: distribution(trials.map(t => t.compile)),
        first_ms: distribution(trials.map(t => t.first_ms)),
        repeat_ms: distribution(trials.map(t => median(t.samples))),
        trials,
    };
}

// コンパイラの Wasm と生成物の Wasm を別プロセスで実行する。
// 各組の実行順を交互に入れ替え、どちらの版も同じ回数だけ先に測定する。
function compare(before: string, after: string, keys: string[]) {
    const reports = [];
    const options = { encoding: "utf8", windowsHide: true, timeout: 60000, maxBuffer: 4 * 1024 * 1024 } as const;
    for (const key of keys) {
        const { expected } = input(key, false);
        assert.equal(input(key, true).expected, expected);
        const groups: Trial[][] = [[], []];
        const binaries = ["", ""];
        for (let i = 0; i < 6; i++) {
            for (const v of [i % 2, 1 - i % 2]) {
                const args = v === 0 ? [before, "legacy"] : [after, "current"];
                const build: Build = JSON.parse(execFileSync(process.execPath,
                    [__filename, "--compile", ...args, key], options));
                if (i === 0) binaries[v] = build.wasm;
                assert.ok(build.wasm === binaries[v], "different output across trials of " + key);
                const raw = execFileSync(process.execPath, [__filename, "--execute", key],
                    { ...options, input: Buffer.from(build.wasm, "base64") });
                groups[v].push({ compile: build.compile, stages: build.stages, ...JSON.parse(raw) });
            }
        }
        const [legacy, current] = groups.map((group, v) => ({
            bytes: Buffer.byteLength(binaries[v], "base64"), ...summarize(group),
        }));
        reports.push({ key, sameWasm: binaries[0] === binaries[1], legacy, current });
    }
    return { node: process.version, v8: process.versions.v8, reports };
}

async function main(args: string[]) {
    const [command, dist, version, key] = args;
    if (command === "--compare" && key) return compare(dist, version, args.slice(3));
    if (command === "--execute" && args.length === 2) return execute(fs.readFileSync(0), input(dist, false).expected);
    if (command === "--compile" && (version === "legacy" || version === "current") && key) {
        return compile(dist, version === "legacy", key);
    }
    throw Error("measure_web_program.cts --compare OLD_DIST NEW_DIST CASE ...");
}

if (require.main === module) {
    main(process.argv.slice(2)).then(result => console.log(JSON.stringify(result))).catch((error: unknown) => {
        console.error(error);
        process.exitCode = 1;
    });
}

// 同じ NEPL 入力に対する Web 版コンパイラのビルド間比較。
// 各ビルドを別の Node.js プロセスで実行し、試行ごとに先頭を交替する。
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { cpus, release } from "node:os";
import { basename, join, resolve } from "node:path";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const { loadCompilerFromDist } = require("../../nodesrc/compiler_loader.js");
const digest = (bytes: Uint8Array | string) => createHash("sha256").update(bytes).digest("hex");

function source(file: string) {
    const bytes = readFileSync(file);
    const text = bytes.toString("utf8");
    assert.ok(Buffer.from(text).equals(bytes), "Invalid UTF-8 in " + file);
    return text;
}

async function trial(profile: string, entry: string, edit: string, out: string, dist: string) {
    const text = source(entry);
    const edited = source(edit);
    assert.notEqual(edited, text, "The edit must change the input");
    const path = "/examples/" + basename(entry);
    const begin = performance.now();
    const { api, meta } = await loadCompilerFromDist(dist);
    const initMs = performance.now() - begin;
    const samples = [];
    let session = new api.CompilerSession();
    try {
        for (const phase of ["first", "fresh", "edit", "repeat", "independent"]) {
            if (phase === "fresh" || phase === "independent") {
                session.free();
                session = new api.CompilerSession();
            }
            const input = phase === "first" || phase === "fresh" ? text : edited;
            const files = {};
            const start = performance.now();
            const wasm = session.compile_source_with_vfs_and_profile(path, input, files, profile);
            const ms = performance.now() - start;
            assert.ok(wasm instanceof Uint8Array && WebAssembly.validate(wasm), phase);
            const stats = JSON.parse(session.loader_cache_stats_json());
            samples.push({ phase, input: digest(input), wasm: digest(wasm), bytes: wasm.length, ms, stats });
            writeFileSync(join(out, phase + ".wasm"), wasm);
        }
    } finally {
        session.free();
    }
    const compiler = readFileSync(meta.wasmPath);
    return {
        compiler: digest(compiler), bytes: compiler.length,
        bindings: digest(readFileSync(meta.jsPath)), initMs, samples,
    };
}

function compare(profile: string, entry: string, edit: string, output: string, paths: string[]) {
    assert.ok(paths.length > 1, "node benchmarks/compiler/variants.mts PROFILE INPUT EDIT OUTPUT DIST DIST ...");
    assert.ok(profile === "debug" || profile === "release");
    const rounds = Number(process.env.NEPL_BENCH_ROUNDS ?? 3);
    assert.ok(Number.isSafeInteger(rounds) && rounds > 0);
    const dir = resolve(output);
    const builds = paths.map(file => resolve(file));
    assert.equal(new Set(builds).size, builds.length);
    mkdirSync(dir, { recursive: true });
    const expected = new Map<string, Buffer>();
    const inputs = [source(entry), source(edit)].map(digest);
    const binaries = new Map<number, string>();
    const bindings = new Map<number, string>();
    const trials = [];
    const started = new Date().toISOString();
    for (let round = 0; round < rounds; round++) {
        for (let step = 0; step < builds.length; step++) {
            const index = (round + step) % builds.length;
            const out = join(dir, round + "-" + index);
            mkdirSync(out);
            const args = [fileURLToPath(import.meta.url), "--trial", profile, entry, edit, out, builds[index]];
            const result: Awaited<ReturnType<typeof trial>> = JSON.parse(
                execFileSync(process.execPath, args, { encoding: "utf8", windowsHide: true, maxBuffer: 16 * 1024 * 1024 }),
            );
            if (round === 0) {
                binaries.set(index, result.compiler);
                bindings.set(index, result.bindings);
            }
            assert.equal(result.compiler, binaries.get(index), "Compiler changed during measurement");
            assert.equal(result.bindings, bindings.get(index), "Bindings changed during measurement");
            for (const row of result.samples) {
                const input = row.phase === "first" || row.phase === "fresh" ? inputs[0] : inputs[1];
                assert.equal(row.input, input, "Source changed during measurement");
                const bytes = readFileSync(join(out, row.phase + ".wasm"));
                assert.equal(digest(bytes), row.wasm);
                const reference = expected.get(input);
                if (reference) assert.ok(bytes.equals(reference), "Wasm mismatch in " + out + " " + row.phase);
                else expected.set(input, bytes);
            }
            trials.push({ round, step, index, ...result });
        }
    }
    const report = {
        started, ended: new Date().toISOString(), rounds, builds, profile, entry, edit, inputs,
        runtime: { node: process.version, v8: process.versions.v8, cpu: cpus()[0]?.model, os: release() },
        trials,
    };
    writeFileSync(join(dir, "results.json"), JSON.stringify(report, null, 2) + "\n");
    console.log(trials.length + " trials, " + trials.reduce((n, t) => n + t.samples.length, 0) + " matching outputs");
}

const args = process.argv.slice(2);
if (args[0] === "--trial") {
    console.log(JSON.stringify(await trial(args[1], args[2], args[3], args[4], args[5])));
} else {
    compare(args[0], args[1], args[2], args[3], args.slice(4));
}

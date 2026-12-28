#!/usr/bin/env node
// 標準出力を使う NEPL プログラムを同じ入力で比較する。コンパイルと実行の計測区間は分離する。
// 各試行は新しいプロセスで開始する。編集時は直前に一度だけ用いた文字列の 1 文字を変更する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const child: typeof import("node:child_process") = require("node:child_process");
const fs: typeof import("node:fs") = require("node:fs");
const os: typeof import("node:os") = require("node:os");
const path: typeof import("node:path") = require("node:path");
const { WASI }: typeof import("node:wasi") = require("node:wasi");
const { loadCompilerFromDist } = require("./compiler_loader.js");

const sample = fs.readFileSync(path.resolve(__dirname, "../examples/helloworld.nepl"), "utf8");
const minimal = String.raw`#entry main
#target std
#import "std/stdio" as *

fn main %impure fn void unit \void:
    println "Hello World!"
`;

type Phase = "first" | "edit" | "repeat";
type Target = "session" | "cli";
type Stage = { stage: string; elapsed_ms: number };
type Counters = Record<string, number>;
type Measurement = {
    phase: Phase; ms: number; bytes: number; stages?: Stage[]; analysis?: unknown; stdout: string;
    status?: string; counters?: Counters;
    compiler_linear_memory_bytes?: number; retained_items?: number; retained_functions?: number;
    bundled_check_bytes?: number;
};

// 各段階で増加した件数を記録する。完成済み Wasm の取得と関数本体の再利用を区別する。
function increments(stats: Record<string, unknown>, previous: Counters): Counters {
    const delta: Counters = {};
    for (const [key, value] of Object.entries(stats)) {
        if (typeof value !== "number") continue;
        if (!/^(loader_entry_edit_(hits|stores)$|typecheck_body_(hits|stores|checked_functions|reused_functions)$|wasm_code_|nepl_obj_direct_call_fragment_|resource_initialized_bundled_(functions|ops)$|resource_summary_value_initialized_function_check_replay_(probe|hit|miss)_functions$|resource_raw_init_summary_recomputations$|resource_summary_value_raw_init_param_facts_plan_skip_functions$|resource_owner_return_summary_recomputations$)/.test(key)) continue;
        if (key.endsWith("_entries") || key.endsWith("_limit")) continue;
        delta[key] = value - (previous[key] ?? 0);
        previous[key] = value;
    }
    return delta;
}
type Trial = {
    target: Target; started: string; bundled: boolean; input: string; compiler: string;
    setup_ms?: number; stdlib?: string; runs: Measurement[];
};

function verify(code: Uint8Array<ArrayBuffer>, directory: string, expected: string): string {
    const name = path.join(directory, "stdout");
    const fd = fs.openSync(name, "w");
    try {
        const wasi = new WASI({ version: "preview1", stdout: fd, returnOnExit: true });
        const module = new WebAssembly.Module(code);
        const instance = new WebAssembly.Instance(module, { wasi_snapshot_preview1: wasi.wasiImport });
        assert.equal(wasi.start(instance), 0);
    } finally {
        fs.closeSync(fd);
    }
    const output = fs.readFileSync(name, "utf8");
    assert.equal(output, expected);
    return output;
}

function programs(input: string) {
    assert.ok(input === "sample" || input === "one", "input must be sample or one");
    const source = input === "sample" ? sample : minimal;
    const output = "Hello World!\n" + (input === "sample" ? "こんにちは世界!\n" : "");
    const edit = source.replace('println "Hello World!"', 'println "Hello World?"');
    assert.notEqual(source, edit);
    return [
        { phase: "first", source, output },
        { phase: "edit", source: edit, output: output.replace("!", "?") },
        { phase: "repeat", source: edit, output: output.replace("!", "?") },
    ] as const;
}

async function measure(target: Target, compiler: string, bundled: boolean, input: string): Promise<Trial> {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), "nepl-compile-"));
    const trial: Trial = { started: new Date().toISOString(), target, compiler, bundled, input, runs: [] };
    const tasks = programs(input);
    const generated: Uint8Array<ArrayBuffer>[] = [];
    try {
        if (target === "session") {
            const start = performance.now();
            const { api, meta } = await loadCompilerFromDist(compiler);
            const session = new api.CompilerSession();
            try {
                session.set_bundled_analysis_enabled(bundled);
                trial.setup_ms = performance.now() - start;
                trial.compiler = meta.wasmFile;
                const previous: Counters = {};
                for (const { phase, source } of tasks) {
                    const begin = performance.now();
                    const bytes = session.compile_source_with_vfs_and_profile("/virtual/hello.nepl", source, {}, "release");
                    const ms = performance.now() - begin;
                    const stats = JSON.parse(session.loader_cache_stats_json());
                    assert.equal(stats.bundled_analysis.enabled, bundled);
                    generated.push(Uint8Array.from(bytes));
                    trial.runs.push({ phase, ms, bytes: bytes.length, stages: stats.compile_stage_timings,
                        status: stats.compile_stage_timing_status, counters: increments(stats, previous),
                        compiler_linear_memory_bytes: stats.compiler_linear_memory_bytes,
                        retained_items: stats.typecheck_body_retained_items,
                        retained_functions: stats.typecheck_body_retained_functions,
                        bundled_check_bytes: stats.bundled_check_bytes,
                        analysis: stats.bundled_analysis, stdout: "" });
                }
                trial.stdlib = session.bundled_stdlib_hash();
                if (process.env.NEPL_VERIFY_FRESH_OUTPUT === "1") {
                    // 比較用コンパイルは全計測の終了後に別のセッションで行う。
                    for (const [index, { source }] of tasks.slice(0, 2).entries()) {
                        const fresh = new api.CompilerSession();
                        try {
                            fresh.set_bundled_analysis_enabled(bundled);
                            const expected = fresh.compile_source_with_vfs_and_profile("/virtual/hello.nepl", source, {}, "release");
                            assert.deepEqual(generated[index], Uint8Array.from(expected));
                        } finally {
                            fresh.free();
                        }
                    }
                }
            } finally {
                session.free();
            }
        } else {
            assert.equal(target, "cli");
            const env = { ...process.env };
            if (bundled) delete env.NEPL_DISABLE_BUNDLED_ANALYSIS;
            else env.NEPL_DISABLE_BUNDLED_ANALYSIS = "1";
            const inputFile = path.join(directory, "hello.nepl");
            const output = path.join(directory, "result");
            // CLI が毎回新しいプロセスで起動するため、セッションの編集時間と区別する。
            for (const { phase, source } of tasks) {
                if (phase !== "repeat") fs.writeFileSync(inputFile, source, "utf8");
                const args = ["-i", inputFile, "-o", output, "--profile", "release", "--stdlib-root", path.resolve(__dirname, "../stdlib")];
                const begin = performance.now();
                const p = child.spawnSync(compiler, args, { env, encoding: "utf8", windowsHide: true });
                const ms = performance.now() - begin;
                if (p.error) throw p.error;
                assert.equal(p.status, 0, p.stderr.slice(-2400));
                const bytes = fs.readFileSync(output + ".wasm");
                generated.push(Uint8Array.from(bytes));
                trial.runs.push({ phase, ms, bytes: bytes.length, stdout: "" });
            }
        }
        for (const [i, item] of tasks.entries()) {
            trial.runs[i].stdout = verify(generated[i], directory, item.output);
        }
        assert.notDeepEqual(generated[0], generated[1]);
        assert.deepEqual(generated[1], generated[2]);
        return trial;
    } finally {
        fs.rmSync(directory, { recursive: true });
    }
}

async function main() {
    const [target, compiler, analysis, input] = process.argv.slice(2);
    assert.ok(target === "session" || target === "cli", "use session DIST or cli EXECUTABLE");
    assert.ok(analysis === "bundled" || analysis === "source", "choose bundled or source");
    const result = await measure(target, path.resolve(compiler), analysis === "bundled", input);
    process.stdout.write(JSON.stringify(result) + "\n");
}
main().catch((error) => { console.error(String(error).slice(0, 2000)); process.exitCode = 1; });

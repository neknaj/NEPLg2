// 同じ UTF-8 入力を Rust 版の Web API とセルフホスト版の CLI に渡す。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { compilerSessionScope, loadCompilerFromDist } = require("../../nodesrc/compiler_loader.js");
const { loadStdlibVfsFromFs, stdlibContentHashFromFs } = require("../../nodesrc/stdlib_vfs_cache.js");
const { invoke }: import("../../nodesrc/compiler_stdio.cts").CompilerStdio = require("../../nodesrc/compiler_stdio.cts");
const { programs, missing }: import("./inputs.cts").Examples = require("./inputs.cts");
type Case = import("./inputs.cts").Case;
type Timings = NonNullable<ReturnType<typeof invoke>["times"]>;
type Diagnostic = { severity: string; code: string; primary: { start: number; end: number } };
type Sample = Timings & { status: string; memory_bytes: number; stages?: unknown };
export type Backend = "rust" | "selfhost";

const entry = "/virtual/entry.nepl";
const root = path.resolve(__dirname, "../..");

async function bootstrap(dist: string, out: string) {
    const { api, meta } = await loadCompilerFromDist(dist);
    const scope = compilerSessionScope(api);
    try {
        const stdlib = path.join(root, "stdlib");
        const files = loadStdlibVfsFromFs(stdlib);
        const source = fs.readFileSync(path.join(root, "examples/compiler/neplc.nepl"), "utf8");
        const start = performance.now();
        const bytes = scope.invoke(() => scope.session.compile_source_with_vfs_and_profile(entry, source, files, "release"));
        const compile_ms = performance.now() - start;
        assert.ok(WebAssembly.validate(bytes));
        fs.writeFileSync(out, bytes);
        return { compile_ms, compiler: meta.wasmFile, bytes: bytes.length, stdlib: stdlibContentHashFromFs(stdlib) };
    } finally {
        scope.free();
    }
}

function checkError(message: string) {
    const { code, start, end } = missing.diagnostic;
    assert.ok(message.startsWith(`error[${code}]`), message);
    assert.ok(message.includes(`<stdin>:${missing.line} (bytes ${start}..${end})`), message);
    assert.match(message, /help: \S/);
}

async function compile(backend: Backend, compiler: string, name: Case, repeats: number, out: string) {
    const input = Buffer.from(name === "missing" ? missing.source : programs[name].source);
    const runs: Sample[] = [];
    let cached: Sample | undefined;
    let artifact: Buffer<ArrayBuffer> | undefined;
    let diagnostic: string | undefined;
    let stdlib: string | undefined;
    let compilerFile = compiler;
    function accept(bytes: Uint8Array, message: string) {
        if (name === "missing") {
            assert.equal(bytes.length, 0);
            assert.ok(message.length);
            diagnostic = message;
            return;
        }
        assert.equal(message, "");
        if (!artifact) {
            artifact = Buffer.from(bytes);
            assert.ok(WebAssembly.validate(artifact));
        } else {
            assert.ok(artifact.equals(bytes), "同じ処理系の再生成結果が初回と異なる。");
        }
    }

    const start = performance.now();
    let load_ms: number;
    if (backend === "selfhost") {
        const module = new WebAssembly.Module(fs.readFileSync(compiler));
        load_ms = performance.now() - start;
        for (let i = 0; i <= repeats; ++i) {
            const result = invoke(module, input);
            assert.ok(result.times, "標準入力の EOF と最初の出力を取得できなかった。");
            assert.equal(result.status, name === "missing" ? 1 : 0, result.diagnostic);
            if (name === "missing") checkError(result.diagnostic);
            accept(result.bytes, result.diagnostic);
            runs.push({ ...result.times, status: result.status ? "failed" : "compiled", memory_bytes: result.memory_bytes });
        }
    } else {
        assert.equal(backend, "rust");
        const { api, meta } = await loadCompilerFromDist(compiler);
        load_ms = performance.now() - start;
        compilerFile = meta.wasmPath;
        for (let i = 0; i <= repeats; ++i) {
            const setup = performance.now();
            const scope = compilerSessionScope(api);
            try {
                const { session } = scope;
                scope.invoke(() => session.set_bundled_analysis_enabled(true));
                const setup_ms = performance.now() - setup;
                function measure(initialization: number): Sample {
                    const begin = performance.now();
                    const source = input.toString("utf8");
                    const ready = performance.now();
                    let code: Uint8Array;
                    let message = "";
                    try {
                        code = scope.invoke(() => session.compile_source_with_vfs_and_profile(entry, source, {}, "release"));
                    } catch (error) {
                        // Web API はコンパイル診断を文字列で返す。トラップやホスト側の例外は試行の失敗とする。
                        if (name !== "missing" || typeof error !== "string") throw error;
                        message = error;
                        code = new Uint8Array();
                    }
                    const emitted = performance.now();
                    const copy = Buffer.from(code);
                    const end = performance.now();
                    accept(copy, message);
                    const stats = JSON.parse(scope.invoke(() => session.loader_cache_stats_json()));
                    assert.equal(stats.bundled_analysis.enabled, true);
                    return {
                        setup_ms: initialization, input_ms: ready - begin, compiler_ms: emitted - ready,
                        output_ms: end - emitted, total_ms: end - begin, status: stats.compile_stage_timing_status,
                        stages: stats.compile_stage_timings, memory_bytes: stats.compiler_linear_memory_bytes,
                    };
                }
                const result = measure(setup_ms);
                assert.equal(result.status, name === "missing" ? "failed" : "compiled");
                runs.push(result);
                if (i === repeats) {
                    stdlib = scope.invoke(() => session.bundled_stdlib_hash());
                    if (name === "missing") {
                        assert.ok(diagnostic?.includes(missing.token), diagnostic);
                        // 構造化診断の取得は、実際のコンパイル失敗を確認し、計時を終えた後に限る。
                        const { diagnostics }: { diagnostics: Diagnostic[] } =
                            scope.invoke(() => session.analyze_semantics_with_vfs(entry, missing.source, {}));
                        const errors = diagnostics.filter(d => d.severity === "error")
                            .map(d => ({ code: d.code, start: d.primary.start, end: d.primary.end }));
                        assert.deepEqual(errors, [missing.diagnostic]);
                    } else {
                        cached = measure(0);
                        assert.equal(cached.status, "cache_hit");
                    }
                }
            } finally {
                scope.free();
            }
        }
    }
    if (name !== "missing") {
        assert.ok(artifact);
        fs.writeFileSync(out, artifact);
    }
    return {
        compiler: compilerFile, stdlib, load_ms, first: runs[0], repeated: runs.slice(1), cached,
        bytes: artifact?.length ?? 0, diagnostic, location: diagnostic ? missing.diagnostic : undefined,
    };
}

if (require.main === module) {
    const [backend, compiler, out, name, repeats] = process.argv.slice(2);
    const job = backend === "bootstrap" ? bootstrap(compiler, out) :
        compile(backend as Backend, compiler, name as Case, Number(repeats), out);
    job.then(result => process.stdout.write(JSON.stringify(result))).catch(error => {
        console.error(error);
        process.exitCode = 1;
    });
}

export type Compilation = Awaited<ReturnType<typeof compile>>;
export type Bootstrap = Awaited<ReturnType<typeof bootstrap>>;
export type Check = { checkError: typeof checkError };
module.exports = { checkError };

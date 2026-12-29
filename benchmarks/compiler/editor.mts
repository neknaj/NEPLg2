// Web 向けの同一コンパイラで汎用 API とエディタ用 API を比較する。
// 例ごと、呼び出し方法ごとにプロセスを作り、初回と同じセッションでの編集を区別する。
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { performance } from "node:perf_hooks";
import { fileURLToPath, pathToFileURL } from "node:url";

const require = createRequire(import.meta.url);
const { loadCompilerFromDist } = require("../../nodesrc/compiler_loader.js");
const dist = resolve(process.env.NEPL_DIST || "dist");
const methods = ["analyze_and_prepare_with_vfs", "analyze_editor_with_vfs"] as const;
const digest = (v: Uint8Array | string) => createHash("sha256").update(v).digest("hex");

async function run(example: string, method: string) {
    const { api, meta } = await loadCompilerFromDist(dist);
    const adapter = pathToFileURL(resolve(dist, "dist_ts/editor-core/language-analysis.js"));
    const { buildEditorUpdatePayloadFromAnalysis } = await import(adapter.href);
    const files = Object.fromEntries(api.get_example_files().map(([k, v]: [string, string]) => ["/examples/" + k, v]));
    const path = "/examples/" + example + ".nepl";
    const initial = files[path];
    assert.equal(typeof initial, "string", "Unknown example " + example);
    const session = new api.CompilerSession();
    try {
        const results = [];
        for (const phase of ["initial", "comment"]) {
            const source = phase === "initial" ? initial : initial + "\n// 編集\n";
            files[path] = source;
            const start = performance.now();
            const semantics = session[method](path, source, files);
            const analyzed = performance.now();
            const wasm = semantics.prepared_wasm;
            assert.ok(semantics.ok && wasm instanceof Uint8Array, "Compilation failed for " + example);
            delete semantics.prepared_wasm;
            const prepared = { wasm, module: await WebAssembly.compile(wasm) };
            const compiled = performance.now();
            const lex = { tokens: semantics.tokens, diagnostics: semantics.diagnostics.filter((d: {stage:string}) => d.stage === "lex") };
            const parse = { ok: semantics.ok, module: null, diagnostics: [] };
            const resolve = semantics.name_resolution;
            const payload = buildEditorUpdatePayloadFromAnalysis(source, {
                path, sourcePath: path, activePath: path, lex, parse, resolve, semantics,
            });
            const packed = performance.now();
            // 複製だけを測る。Worker の待ち行列、ブラウザの描画、画面の更新は含まない。
            const copy = structuredClone({ type: "analysis-result", requestId: 1, prepared, lex, parse, resolve, semantics, payload });
            const end = performance.now();
            const stats = JSON.parse(session.loader_cache_stats_json());
            results.push({
                phase, source: digest(source), wasm: digest(copy.prepared.wasm), wasmBytes: wasm.length,
                tokens: digest(JSON.stringify(copy.payload.tokens)),
                highlights: digest(JSON.stringify(copy.payload.semanticHighlightTokens)),
                diagnostics: digest(JSON.stringify(copy.payload.diagnostics)),
                references: resolve.references.length, definitions: resolve.definitions.length,
                expressions: semantics.expressions.length,
                ms: { analysis: analyzed - start, compileModule: compiled - analyzed, payload: packed - compiled,
                    clone: end - packed, total: end - start },
                stages: stats.compile_stage_timings,
            });
        }
        return { example, method, compiler: digest(readFileSync(meta.wasmPath)), results };
    } finally {
        session.free();
    }
}

if (process.argv[2] === "--sample") {
    console.log(JSON.stringify(await run(process.argv[3], process.argv[4])));
} else {
    const rounds = Number(process.argv[2] ?? 3);
    assert.ok(Number.isSafeInteger(rounds) && rounds > 0);
    const chosen = process.argv.slice(3);
    const samples = [];
    for (const example of chosen.length ? chosen : ["gui_counter", "fib", "helloworld"]) {
        for (let i = 0; i < rounds; ++i) {
            const pair = [];
            for (const method of i % 2 ? [...methods].reverse() : methods) {
                const args = [fileURLToPath(import.meta.url), "--sample", example, method];
                const result = JSON.parse(execFileSync(process.execPath, args, { encoding: "utf8", windowsHide: true }));
                pair.push(result);
            }
            assert.equal(pair[0].compiler, pair[1].compiler);
            for (const index of [0, 1]) {
                const [a, b] = pair.map(p => p.results[index]);
                for (const field of ["phase", "source", "wasm", "tokens", "highlights", "diagnostics"]) {
                    assert.equal(a[field], b[field], example + " " + a.phase + " " + field);
                }
            }
            samples.push(...pair);
        }
    }
    console.log(JSON.stringify({ date: new Date().toISOString(), node: process.version, rounds, samples }, null, 2));
}

import { strict as assert } from "node:assert";
import { createRequire, stripTypeScriptTypes } from "node:module";
import { test } from "node:test";
import { preparationCancelled, preparedRun, schedulePreparation, trackPreparation } from "../web/src/runtime/prepared-run.ts";

const require = createRequire(import.meta.url);
const { loadCompilerFromCandidates } = require("./compiler_loader.js");
const { candidateDistDirs } = require("./util_paths.js");

test("通常のコンパイルと編集中の解析で検査結果と Wasm が一致する", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const analysis = new api.CompilerSession();
    const compiler = new api.CompilerSession();
    const path = "/src/main.nepl";
    const source = `#entry main
#target core
#no_prelude
#import "./value" as *
fn main %fn void i32 \\void: value
`;
    const lookup = (value: string) => ({ "/src/value.nepl": `pub fn value %fn void i32 \\void: ${value}\n` });
    try {
        for (const n of [7, 23, -1]) {
            const vfs = lookup(String(n));
            const result = analysis.analyze_and_prepare_with_vfs(path, source, vfs);
            const { prepared_wasm, ...semantics } = result;
            assert.equal(semantics.ok, true, JSON.stringify(semantics.diagnostics));
            assert.ok(prepared_wasm instanceof Uint8Array);
            assert.deepEqual(semantics, api.analyze_semantics_with_vfs(path, source, vfs));
            const expected = compiler.compile_outputs_with_vfs(path, source, vfs, "wasm", false);
            assert.deepEqual(prepared_wasm, expected.wasm);
            const module = await WebAssembly.compile(prepared_wasm);
            const main = new WebAssembly.Instance(module).exports.main as () => number;
            assert.equal(main(), n);
        }
        for (const vfs of [lookup("false"), {}, lookup("undefined_name")]) {
            const failed = analysis.analyze_and_prepare_with_vfs(path, source, vfs);
            assert.equal(failed.ok, false);
            assert.equal(failed.prepared_wasm, undefined);
            assert.ok(failed.diagnostics.length > 0);
            assert.deepEqual(failed, api.analyze_semantics_with_vfs(path, source, vfs));
            const stats = JSON.parse(analysis.loader_cache_stats_json());
            assert.equal(stats.compile_stage_timing_status, "failed");
            assert.ok(!stats.compile_stage_timings.some((t: Stage) => t.stage === "wasm_codegen"));
        }
        const restored = analysis.analyze_and_prepare_with_vfs(path, source, lookup("42"));
        assert.equal(run(restored.prepared_wasm), 42);
        const library = analysis.analyze_and_prepare_with_vfs("/lib.nepl", "#no_prelude\npub fn id %fn i32 i32 \\x: x\n", {});
        assert.equal(library.ok, true);
        assert.equal(library.prepared_wasm, undefined);
        assert.equal(JSON.parse(analysis.loader_cache_stats_json()).compile_stage_timing_status, "analyzed");
    } finally {
        analysis.free();
        compiler.free();
    }
});

type Stage = { stage: string; elapsed_ms: number };

test("事前読み込みと同期解析は依存先を再利用し、VFS の上書きと診断を分離する", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    const separate = new api.CompilerSession();
    const path = "/src/main.nepl";
    const source = String.raw`#entry main
#target core
#no_prelude
#import "core/math/i32" as *
fn main %fn void i32 \void: add 2 3
`;
    const edited = source.replace("2 3", "2 7");
    const stats = () => JSON.parse(session.loader_cache_stats_json());
    const analyze = (text: string, files: Record<string, string>) => {
        const result = session.analyze_semantics_with_vfs(path, text, files);
        assert.deepEqual(result, api.analyze_semantics_with_vfs(path, text, files));
        assert.equal(result.prepared_wasm, undefined);
        assert.equal(stats().compile_stage_timing_status, result.ok ? "analyzed" : "failed");
        assert.ok(!stats().compile_stage_timings.some((stage: Stage) => stage.stage === "wasm_codegen"));
        return result;
    };
    try {
        const warmed = session.prewarm_loader_cache_for_source(path, source);
        assert.ok(warmed > 0);
        assert.equal(session.prewarm_loader_cache_for_source(path, source), warmed);
        assert.equal(analyze(source, {}).ok, true);
        const initial = stats();
        assert.equal(analyze(edited, {}).ok, true);
        const next = stats();
        assert.ok(initial.loader_entry_edit_retained_files > 1);
        assert.equal(next.loader_entry_edit_hits, initial.loader_entry_edit_hits + 1);
        assert.equal(next.parsed_module_hits, initial.parsed_module_hits);
        const override = "/stdlib/core/math/i32.nepl";
        const files: Record<string, string> = {
            [override]: "#no_prelude\npub fn add %fn i32 fn i32 bool \\_\\_: true\n",
        };
        const bad = analyze(edited, files);
        assert.equal(bad.ok, false);
        assert.ok(bad.diagnostics.length > 0);
        assert.equal(separate.analyze_semantics_with_vfs(path, edited, {}).ok, true);
        files[override] = "#no_prelude\npub fn add %fn i32 fn i32 i32 \\_\\_: 37\n";
        assert.equal(analyze(edited, files).ok, true);
        assert.equal(run(session.compile_source_with_vfs_and_profile(path, edited, files, "debug")), 37);
        delete files[override];
        assert.equal(analyze(edited, files).ok, true);
        assert.equal(run(session.compile_source_with_vfs_and_profile(path, edited, files, "debug")), 9);
        assert.equal(analyze(edited.replace("2 7", "2 true"), {}).ok, false);
        session.clear_loader_cache();
        assert.equal(stats().parsed_module_hits, 0);
        assert.equal(analyze(source, {}).ok, true);
    } finally {
        session.free();
        separate.free();
    }
});

function run(wasm: Uint8Array<ArrayBuffer>) {
    return (new WebAssembly.Instance(new WebAssembly.Module(wasm)).exports.main as () => number)();
}

test("通常コンパイルと編集時の準備は未変更関数の検査を双方向に再利用する", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    const path = "/src/main.nepl";
    const source = (n: number) => `#entry main
#target core
#no_prelude
fn identity %fn i32 i32 \\x: x
fn main %fn void i32 \\void: identity ${n}
`;
    const files = { [path]: source(1) };
    const stats = () => JSON.parse(session.loader_cache_stats_json());
    const compile = (n: number) => session.compile_outputs_with_vfs(path, source(n), files, "wasm", false).wasm;
    const prepare = (text: string) => {
        const { prepared_wasm, ...semantics } = session.analyze_and_prepare_with_vfs(path, text, files);
        assert.deepEqual(semantics, api.analyze_semantics_with_vfs(path, text, files));
        assert.equal(semantics.ok, true);
        return prepared_wasm;
    };
    try {
        assert.equal(run(compile(7)), 7);
        const first = stats();
        assert.equal(run(prepare(source(8))), 8);
        const edited = stats();
        assert.equal(edited.compile_stage_timing_status, "prepared");
        const timings: Stage[] = edited.compile_stage_timings;
        for (const name of ["web_loader_load", "web_editor_name_resolution", "web_dependency_public_surface_hash",
                            "resource_typecheck", "typed_hir_inspect", "resource_static_check", "wasm_validate"]) {
            assert.equal(timings.filter(t => t.stage === name).length, 1, name);
        }
        assert.ok(timings.every(t => Number.isFinite(t.elapsed_ms) && t.elapsed_ms >= 0));
        assert.ok(edited.resource_summary_value_lazy_pass_hits > first.resource_summary_value_lazy_pass_hits);
        assert.equal(run(compile(9)), 9);
        const compiled = stats();
        assert.equal(compiled.compile_stage_timing_status, "compiled");
        assert.ok(compiled.resource_summary_value_lazy_pass_hits > edited.resource_summary_value_lazy_pass_hits);
        assert.equal(compiled.compiled_output_cache_hits, first.compiled_output_cache_hits);
        assert.equal(run(prepare("// 位置を変更する。\n" + source(9))), 9);
        session.clear_loader_cache();
        assert.equal(stats().resource_summary_value_lazy_pass_hits, 0);
        assert.equal(run(prepare(source(7))), 7);
        assert.equal(stats().resource_summary_value_lazy_pass_hits, 0);
    } finally {
        session.free();
    }
});

test("依存先の二重移動は型情報を保持して診断し、訂正後の本文を実行する", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    const path = "/src/main.nepl";
    const source = `#entry main
#target core
#no_prelude
#import "./value" as *
fn main %fn void i32 \\void: value
`;
    const files = (body: string) => ({ "/src/value.nepl": `#no_prelude
struct Token:
    value %i32
fn consume %fn Token unit \\token:
    unit
pub fn value %fn void i32 \\void:
    let token Token 7
    consume token
    ${body}
` });
    try {
        const ok = session.compile_outputs_with_vfs(path, source, files("7"), "wasm", false);
        assert.equal(run(ok.wasm), 7);
        const invalid = files("consume token\n    8");
        const result = session.analyze_and_prepare_with_vfs(path, source, invalid);
        assert.equal(result.ok, false);
        assert.equal(result.prepared_wasm, undefined);
        const moved = result.diagnostics.find((d: { code: string }) => d.code === "resource.cell.moved");
        assert.equal(moved?.primary.file_path, "/src/value.nepl", JSON.stringify(result.diagnostics));
        assert.ok(result.functions.length > 0);
        assert.deepEqual(result, api.analyze_semantics_with_vfs(path, source, invalid));
        const stats = JSON.parse(session.loader_cache_stats_json());
        assert.equal(stats.compile_stage_timing_status, "failed");
        assert.ok(stats.compile_stage_timings.some((t: Stage) => t.stage === "resource_static_check"));
        assert.throws(() => session.compile_outputs_with_vfs(path, source, invalid, "wasm", false));
        assert.equal(run(session.analyze_and_prepare_with_vfs(path, source, files("23")).prepared_wasm), 23);
    } finally {
        session.free();
    }
});

test("準備中の結果を共有し、依存先と設定が異なる要求を除外する", async () => {
    const workspace = {};
    const compiler = { moduleUrl: "compiler.js", wasmUrl: "compiler.wasm" };
    const snapshot = { "/test.nepl": "unsaved", "/other.nepl": "first" };
    const request = {
        entryPath: "/test.nepl", compiler, source: "unsaved", compileVfsData: snapshot,
        compilerMode: "rust", emitValues: ["wasm"], attachSource: false,
    };
    const wasm = Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0);
    const output = { wasm, module: new WebAssembly.Module(wasm) };
    const input = { compiler, text: request.source, path: request.entryPath, vfsSnapshot: snapshot };
    const pending = Promise.resolve({ prepared: output });
    trackPreparation(workspace, input, pending);
    const first = preparedRun(workspace, request);
    assert.ok(first);
    assert.equal(preparedRun(workspace, request), first);
    assert.equal(await first, output);
    assert.equal(preparedRun({}, request), null);
    const changes: Partial<Parameters<typeof preparedRun>[1]>[] = [
        { entryPath: "/other.nepl" }, { source: "saved" }, { compiler: { ...compiler, moduleUrl: "new.js" } },
        { compiler: { ...compiler, wasmUrl: "other.wasm" } }, { compilerMode: "selfhost" },
        { compileVfsData: {} }, { compileVfsData: { ...snapshot, "/new.nepl": "data" } },
        { compileVfsData: { ...snapshot, "/other.nepl": "second" } },
        { compileVfsData: { ...snapshot, "/test.nepl": "saved" } },
        { compileVfsData: { "/other.nepl": "first" } },
        { emitValues: ["wasm", "wat"] }, { attachSource: true },
    ];
    for (const fields of changes) assert.equal(preparedRun(workspace, { ...request, ...fields }), null);
    assert.equal(preparedRun(workspace, {
        ...request, compileVfsData: { "/other.nepl": "first", "/test.nepl": "unsaved" },
    }), first);
    snapshot["/other.nepl"] = "edited";
    assert.equal(preparedRun(workspace, request), null);
    trackPreparation(workspace, input, Promise.resolve({}));
    assert.equal(await preparedRun(workspace, request), null);
});

function preparationFixture() {
    const fs = require("node:fs");
    const vm = require("node:vm");
    const compiler = { moduleUrl: "compiler.js", wasmUrl: "compiler.wasm" };
    const document = (entryPath: string) => ({
        entryPath, compiler, source: "source " + entryPath,
        compileVfsData: { [entryPath]: "source " + entryPath },
        compilerMode: "rust", emitValues: ["wasm"], attachSource: false,
    });
    const overlay: Record<string, string> = {};
    const workspace = { serializeForCompile: () => ({ ...overlay }) };
    const timers = new Set<() => void>();
    const workers: SimulatedWorker[] = [];
    const wasm = Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0);
    const output = { wasm, module: new WebAssembly.Module(wasm) };
    class SimulatedWorker {
        requests: { requestId: number; path: string }[] = [];
        terminated = false;
        onmessage!: (event: { data: object }) => void;
        onmessageerror!: () => void;
        onerror!: (event: { message: string }) => void;
        constructor() { workers.push(this); }
        postMessage(request: { requestId: number; path: string }) { this.requests.push(request); }
        terminate() { this.terminated = true; }
        finish() {
            this.onmessage({ data: {
                type: "analysis-result", requestId: this.requests.at(-1)!.requestId,
                prepared: output, payload: { tokens: [], diagnostics: [] },
            } });
        }
    }
    const window: any = { NEPLPlaygroundLanguageAnalysis: { buildEditorUpdatePayloadFromAnalysis: () => ({}) } };
    const source = fs.readFileSync(new URL("../web/src/language/neplg2/neplg2-provider.ts", import.meta.url), "utf8");
    vm.runInNewContext(stripTypeScriptTypes(source), {
        window, Worker: SimulatedWorker,
        setTimeout: (fn: () => void) => { timers.add(fn); return fn; },
        clearTimeout: (fn: () => void) => timers.delete(fn),
    });
    const createProvider = () => new window.NEPLg2LanguageProvider({
        vfs: workspace, compilerAssets: compiler, schedulePreparation, trackPreparation,
    });
    const provider = createProvider();
    const open = (path: string, target = provider) => {
        const request = document(path);
        target.replaceDocument({ path, text: request.source });
        return request;
    };
    return { workspace, workers, output, open, timers, provider, createProvider, overlay, compiler };
}

test("解析の予約中、実行中、完了後の Run は同じ一回の準備を共有する", async () => {
    const { workspace, workers, output, open, timers } = preparationFixture();
    const request = open("/first.nepl");
    let pending = 0;
    const run = () => preparedRun(workspace, request, () => pending++);
    assert.equal(workers.length, 0);
    assert.equal(preparedRun(workspace, { ...request, emitValues: ["wat"] }), null);
    assert.equal(preparedRun(workspace, { ...request, source: "different" }), null);
    assert.equal(workers.length, 0);
    const first = run();
    assert.ok(first);
    assert.equal(timers.size, 0);
    assert.equal(run(), first);
    assert.equal(pending, 2);
    workers[0].finish();
    assert.equal(await first, output);
    assert.equal(await run(), output);
    assert.equal(pending, 2);
    assert.equal(workers.length, 1);
    assert.deepEqual(workers[0].requests.map(r => r.path), [request.entryPath]);
});

test("同じ文書の再選択は予約、解析中、完了後の準備と構文木を共有する", async () => {
    const { workspace, workers, output, open, timers, provider } = preparationFixture();
    const request = open("/same.nepl");
    const timer = [...timers][0];
    open(request.entryPath);
    assert.ok(timers.has(timer));
    const run = preparedRun(workspace, request);
    assert.ok(run);
    open(request.entryPath);
    assert.equal(preparedRun(workspace, request), run);
    assert.equal(workers[0].terminated, false);
    workers[0].finish();
    assert.equal(await run, output);
    open(request.entryPath);
    assert.equal(preparedRun(workspace, request), run);

    const parse = [...timers][0];
    assert.equal(provider.getAst(), null);
    assert.ok(timers.delete(parse));
    parse();
    assert.equal(provider.getAst(), null);
    assert.equal(workers[0].terminated, false);
    assert.equal(timers.size, 0);
    assert.equal(workers[0].requests.length, 2);
    const root = { kind: "Module" };
    workers[0].onmessage({ data: {
        type: "structural-result", requestId: workers[0].requests[1].requestId, module: { root },
    } });
    await Promise.resolve();
    assert.equal(provider.getAst(), root);
    assert.equal(workers.length, 1);
    provider.dispose();
});

test("同じ本文でも依存先の追加、変更、削除とコンパイラの交替で再解析する", async () => {
    const { workspace, workers, output, open, provider, overlay, compiler } = preparationFixture();
    const path = "/same.nepl";
    const dependency = "/dependency.nepl";
    for (const text of [undefined, "first", "second", undefined]) {
        if (text === undefined) delete overlay[dependency];
        else overlay[dependency] = text;
        const input = open(path);
        const checked = preparedRun(workspace, {
            ...input, compileVfsData: { ...overlay, ...input.compileVfsData },
        });
        assert.ok(checked);
        workers[0].finish();
        assert.equal(await checked, output);
    }
    assert.equal(workers.length, 1);
    assert.equal(workers[0].requests.length, 4);

    compiler.wasmUrl = "next.wasm";
    const run = preparedRun(workspace, open(path));
    assert.ok(run);
    assert.ok(workers[0].terminated);
    assert.equal(workers.length, 2);
    overlay[dependency] = "third";
    const input = open(path);
    const next = preparedRun(workspace, {
        ...input, compileVfsData: { ...overlay, ...input.compileVfsData },
    });
    assert.ok(next);
    assert.equal(await run, preparationCancelled);
    workers[1].finish();
    assert.ok(workers[1].terminated);
    workers[2].finish();
    assert.equal(await next, output);
    provider.dispose();
});

test("同じ入力の準備済み結果を別ペインの未完了と準備失敗より優先する", async () => {
    const { workspace, workers, output, open, provider, createProvider, timers } = preparationFixture();
    const request = open("/same.nepl");
    const first = preparedRun(workspace, request);
    assert.ok(first);
    const right = createProvider();
    open(request.entryPath, right);
    const timer = [...timers][0];
    assert.ok(timers.delete(timer));
    timer();
    workers[1].finish();
    await Promise.resolve();
    const ready = preparedRun(workspace, request);
    assert.ok(ready);
    assert.notEqual(ready, first);
    assert.equal(await ready, output);
    workers[0].onmessage({ data: {
        type: "analysis-result", requestId: workers[0].requests[0].requestId,
        payload: { tokens: [], diagnostics: [] },
    } });
    assert.equal(await first, null);
    assert.equal(preparedRun(workspace, request), ready);
    right.dispose();
    assert.equal(preparedRun(workspace, request), null);
    provider.dispose();
});

test("別文書への切り替えは実行待ちの準備だけを中断し、後続の Run に古い結果を渡さない", async () => {
    const { workspace, workers, output, open } = preparationFixture();
    const first = open("/first.nepl");
    const old = preparedRun(workspace, first);
    const second = open("/second.nepl");
    const next = preparedRun(workspace, second);
    assert.ok(old && next);
    assert.ok(workers[0].terminated);
    workers[0].finish();
    workers[0].onerror({ message: "late event" });
    assert.equal(await old, preparationCancelled);
    assert.equal(preparedRun(workspace, first), null);
    assert.equal(preparedRun(workspace, second), next);
    workers[1].finish();
    assert.equal(await next, output);
    assert.equal(workers.length, 2);
});

test("Worker の受信失敗時は通常コンパイルへの切り替えが完了する", async () => {
    const { workspace, workers, open } = preparationFixture();
    const request = open("/example.nepl");
    const run = preparedRun(workspace, request);
    assert.ok(run);
    workers[0].onmessageerror();
    assert.equal(await run, null);
    assert.ok(workers[0].terminated);
    assert.equal(preparedRun(workspace, request), null);
});

test("分割したエディタの準備を共有し、閉じたエディタの Worker と結果だけを解放する", async () => {
    const { workspace, workers, output, open, provider, createProvider, timers } = preparationFixture();
    const right = createProvider();
    const leftInput = open("/left.nepl");
    const rightInput = open("/right.nepl", right);
    const leftRun = preparedRun(workspace, leftInput);
    const rightRun = preparedRun(workspace, rightInput);
    assert.ok(leftRun && rightRun);
    assert.equal(preparedRun(workspace, leftInput), leftRun);
    workers[0].finish();
    assert.equal(await leftRun, output);
    right.dispose();
    assert.equal(await rightRun, preparationCancelled);
    assert.ok(workers[1].terminated);
    assert.equal(preparedRun(workspace, rightInput), null);
    assert.equal(preparedRun(workspace, leftInput), leftRun);
    provider.dispose();
    assert.ok(workers[0].terminated);
    assert.equal(preparedRun(workspace, leftInput), null);
    const queued = createProvider();
    const request = open("/queued.nepl", queued);
    queued.dispose();
    assert.equal(timers.size, 0);
    assert.equal(preparedRun(workspace, request), null);
    assert.equal(workers.length, 2);
});

test("編集用の応答は編集中の参照と定義 ID だけで候補と診断位置を再現する", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    const path = "/src/main.nepl";
    const source = String.raw`#entry main
#target core
#no_prelude
#import "./values" as *
// 日本語と UTF-16 の補助文字 𠮷
fn main %fn void i32 \void:
    let chosen %i32 select 42
    chosen
`;
    const dependency = String.raw`// 参照先の行と列を照合する。
pub fn select %fn i32 i32 \number:
    let hidden number
    hidden

pub fn select %fn bool bool \condition: condition
`;
    const files = { "/src/values.nepl": dependency };
    try {
        const full = session.analyze_and_prepare_with_vfs(path, source, files);
        const slim = session.analyze_editor_with_vfs(path, source, files);
        assert.equal(full.ok, true, JSON.stringify(full.diagnostics));
        assert.equal(slim.ok, full.ok);
        assert.deepEqual(slim.prepared_wasm, full.prepared_wasm);
        assert.equal(run(slim.prepared_wasm), 42);
        assert.deepEqual(slim.diagnostics, full.diagnostics);
        assert.deepEqual(slim.tokens, full.tokens);
        assert.deepEqual(slim.token_classifications, full.token_classifications);
        assert.ok(full.expressions.length > 0);
        assert.deepEqual(slim.expressions, []);
        assert.deepEqual(slim.token_hints, []);
        assert.ok(full.name_resolution.references.length > slim.name_resolution.references.length);
        assert.ok(slim.name_resolution.references.every(r => r.span.file_id === 0));
        assert.ok(!slim.name_resolution.definitions.some(d => d.name === "hidden"));
        const declarations = new Map(slim.name_resolution.definitions.map(d => [d.id, d]));
        const select = full.token_resolution.find(t => t.name === "select" && t.resolved_def_id != null);
        assert.ok(select && select.candidate_def_ids.length === 2);
        assert.match(select.resolved_definition.span.file_path, /values\.nepl$/);
        assert.equal(slim.token_resolution.length, full.token_resolution.length);
        for (const [index, item] of slim.token_resolution.entries()) {
            const { resolved_definition, candidate_definitions, ...expected } = full.token_resolution[index];
            assert.deepEqual(item, expected);
            assert.deepEqual(declarations.get(item.resolved_def_id) ?? null, resolved_definition);
            assert.deepEqual(item.candidate_def_ids.map(id => declarations.get(id)), candidate_definitions);
        }
        const display = ({ inferred_expr_id, ...fields }) => fields;
        assert.deepEqual(slim.token_semantics.map(display), full.token_semantics.map(display));
        for (const input of [source.replace("select 42", "select false"), source.replace("chosen\n", "missing\n")]) {
            const expected = session.analyze_and_prepare_with_vfs(path, input, files);
            const rejected = session.analyze_editor_with_vfs(path, input, files);
            assert.equal(rejected.ok, false);
            assert.equal(rejected.prepared_wasm, undefined);
            assert.ok(rejected.diagnostics.length > 0);
            assert.deepEqual(rejected.diagnostics, expected.diagnostics);
        }
    } finally {
        session.free();
    }
});

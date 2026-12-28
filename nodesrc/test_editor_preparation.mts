import { strict as assert } from "node:assert";
import { createRequire } from "node:module";
import { test } from "node:test";
import { preparedRun, trackPreparation } from "../web/src/runtime/prepared-run.ts";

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

import { strict as assert } from "node:assert";
import { createRequire } from "node:module";
import { test } from "node:test";

const require = createRequire(import.meta.url);
const { loadCompilerFromCandidates } = require("./compiler_loader.js");
const { candidateDistDirs } = require("./util_paths.js");
const path = "/src/main.nepl";
const text = (value: string) => [
    "#entry main", "#target core", "#no_prelude", '#import "core/str" as *',
    'fn main %fn void i32 \\void: byte_at_or "' + value + '" 0 -1', "",
].join("\n");

function run(wasm: Uint8Array<ArrayBuffer>) {
    return (new WebAssembly.Instance(new WebAssembly.Module(wasm)).exports.main as () => number)();
}

test("同じ命令と型表の検査結果を再利用し、現在の文字列で Wasm を生成する", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    const stats = () => JSON.parse(session.loader_cache_stats_json());
    const compile = (value: string) => session.compile_source_with_vfs_and_profile(path, text(value), {}, "debug");
    try {
        const first = compile("A");
        assert.equal(run(first), 65);
        const before = stats();
        assert.equal(before.resource_generation.cold, 1);
        assert.equal(before.resource_generation.checks, 1);
        assert.ok(before.compile_stage_timings.some((t: { stage: string }) => t.stage === "resource_summary_cache_context"));
        const initialization = [
            "resource_initialized_dependency_graph",
            "resource_initialized_raw_alias_summaries",
            "resource_initialized_i32_scalar_summaries",
            "resource_initialized_raw_init_summaries",
            "resource_initialized_collection_slot_summaries",
            "resource_initialized_function_checks",
            "resource_static_initialized_moves",
        ];
        const measured = before.compile_stage_timings.filter((t: { stage: string }) => initialization.includes(t.stage));
        assert.deepEqual(measured.map((t: { stage: string }) => t.stage), initialization);
        for (const timing of measured) {
            assert.ok(Number.isFinite(timing.elapsed_ms) && timing.elapsed_ms >= 0, timing.stage);
        }
        const changed = compile("B");
        assert.equal(run(changed), 66);
        assert.notDeepEqual(changed, first);
        const after = stats();
        assert.equal(after.resource_generation.hits, 1);
        assert.equal(after.resource_generation.checks, 1);
        assert.equal(after.loader_entry_edit_hits, before.loader_entry_edit_hits + 1);
        assert.equal(after.resource_generation.dependency_snapshot_hits, 2);
        assert.equal(after.resource_generation.file_comparisons, 0);
        assert.equal(after.resource_initialized_function_checks, before.resource_initialized_function_checks);
        assert.equal(after.resource_owner_obligation_function_checks, before.resource_owner_obligation_function_checks);
        assert.equal(after.compiled_output_cache_hits, before.compiled_output_cache_hits);
        const stages = after.compile_stage_timings.map((t: { stage: string }) => t.stage);
        for (const stage of ["resource_typecheck", "resource_static_lowering", "resource_static_lowering_coverage",
            "resource_generation_replay", "resource_drop_bridge", "insert_resource_drops", "wasm_validate"]) {
            assert.ok(stages.includes(stage), stage);
        }
        for (const stage of ["resource_summary_cache_context", ...initialization, "resource_static_drop_elaboration_plan",
            "resource_static_borrow_lifetimes", "resource_static_effect_boundaries", "resource_static_owner_obligations"]) {
            assert.ok(!stages.includes(stage), stage);
        }
        const fresh = new api.CompilerSession();
        try {
            assert.deepEqual(changed, fresh.compile_source_with_vfs_and_profile(path, text("B"), {}, "debug"));
        } finally {
            fresh.free();
        }
        // 生成物全体の再利用では Resource IR を検査しない。別の世代を引き継がない。
        assert.deepEqual(compile("A"), first);
        assert.equal(stats().compiled_output_cache_hits, before.compiled_output_cache_hits + 1);
        assert.equal(run(compile("C")), 67);
        assert.equal(stats().resource_generation.cold, 2);
        session.clear_loader_cache();
        assert.equal(stats().resource_generation.hits, 0);
        assert.equal(stats().resource_generation.stores, 0);
    } finally {
        session.free();
    }
});

test("直前の生成物を再取得しても次の編集で検査結果を再利用できる", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    const stats = () => JSON.parse(session.loader_cache_stats_json());
    const compile = (source: string) => session.compile_source_with_vfs_and_profile(path, source, {}, "debug");
    try {
        const first = compile(text("A"));
        const before = stats();
        assert.deepEqual(compile(text("A")), first);
        assert.deepEqual(session.compile_outputs_with_vfs(path, text("A"), {}, "wasm", false).wasm, first);
        const repeated = stats();
        assert.equal(repeated.compiled_output_cache_exact_hits, 2);
        assert.deepEqual(repeated.resource_generation, before.resource_generation);
        assert.equal(run(compile(text("B"))), 66);
        const changed = stats().resource_generation;
        assert.equal(changed.hits, 1);
        assert.equal(changed.checks, 1);

        // コメントを除いた一致では、生成物を再利用しても検査対象の位置は異なる。
        assert.equal(run(compile("// 注記\n" + text("B"))), 66);
        assert.equal(stats().compiled_output_cache_hits, 3);
        assert.equal(stats().resource_generation.invalidations, changed.invalidations + 1);
        assert.equal(run(compile(text("C"))), 67);
        assert.equal(stats().resource_generation.cold, 2);

        // エディタの検査が間に入ると、最後に保存した生成物と直前の検査対象が分かれる。
        const prepared = session.analyze_and_prepare_with_vfs(path, text("D"), {});
        assert.equal(run(prepared.prepared_wasm), 68);
        const editor = stats().resource_generation;
        assert.equal(run(compile(text("C"))), 67);
        assert.equal(stats().resource_generation.invalidations, editor.invalidations + 1);
        assert.equal(run(compile(text("E"))), 69);
        assert.equal(stats().resource_generation.cold, editor.cold + 1);
    } finally {
        session.free();
    }
});

test("フィールド名の置換は lowering 後の射影の違いとして検出する", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    const source = [
        "#entry main", "#target core", "#no_prelude", '#import "core/field" as *',
        "struct Pair:", "    x %i32", "    y %i32",
        "fn main %fn void i32 \\void:", "    let pair Pair 11 29", '    get pair "x"', "",
    ].join("\n");
    try {
        const compile = (body: string) => session.compile_source_with_vfs_and_profile(path, body, {}, "debug");
        assert.equal(run(compile(source)), 11);
        assert.equal(run(compile(source.replace('"x"', '"y"'))), 29);
        const { resource_generation } = JSON.parse(session.loader_cache_stats_json());
        assert.equal(resource_generation.misses, 1);
        assert.equal(resource_generation.hits, 0);
        assert.equal(resource_generation.checks, 2);
    } finally {
        session.free();
    }
});

test("編集時の診断と出力が新規セッションと一致し、失敗と標準ライブラリの上書きで世代を破棄する", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    const stats = () => JSON.parse(session.loader_cache_stats_json()).resource_generation;
    function prepare(source: string, vfs: Record<string, string> = {}) {
        const result = session.analyze_and_prepare_with_vfs(path, source, vfs);
        const fresh = new api.CompilerSession();
        try {
            const expected = fresh.analyze_and_prepare_with_vfs(path, source, vfs);
            assert.deepEqual(result.diagnostics, expected.diagnostics);
            assert.deepEqual(result.prepared_wasm, expected.prepared_wasm);
            assert.equal(result.ok, expected.ok);
        } finally {
            fresh.free();
        }
        return result;
    }
    try {
        assert.equal(run(prepare(text("A")).prepared_wasm), 65);
        assert.equal(run(prepare(text("B")).prepared_wasm), 66);
        assert.equal(stats().hits, 1);
        const invalid = prepare(text("C").replace("0 -1", "true -1"));
        assert.equal(invalid.ok, false);
        assert.equal(invalid.prepared_wasm, undefined);
        assert.ok(invalid.diagnostics.length);
        assert.equal(run(prepare(text("D")).prepared_wasm), 68);
        assert.equal(stats().cold, 2);
        assert.equal(run(prepare(text("E"), { "/stdlib/unused.nepl": "#no_prelude\n" }).prepared_wasm), 69);
        assert.equal(run(prepare(text("F")).prepared_wasm), 70);
        assert.equal(stats().cold, 3);
        assert.equal(stats().hits, 1);
    } finally {
        session.free();
    }
});

test("依存先の警告と関連する定義位置はコメント移動と本文の編集を反映する", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    const library = [
        "#no_prelude",
        "fn outer %fn void i32 \\void: 0",
        "pub fn value %fn i32 i32 \\outer: outer", "",
    ].join("\n");
    const main = (n: number) => [
        "#entry main", "#target core", "#no_prelude", '#import "./value" as *',
        "fn main %fn void i32 \\void: value " + n, "",
    ].join("\n");
    const files = (lib: string) => ({ "/src/value.nepl": lib });
    const stats = () => JSON.parse(session.loader_cache_stats_json());
    const inspect = (n: number, lib: string) => {
        const result = session.analyze_and_prepare_with_vfs(path, main(n), files(lib));
        const fresh = new api.CompilerSession();
        try {
            const expected = fresh.analyze_and_prepare_with_vfs(path, main(n), files(lib));
            assert.equal(result.ok, true);
            assert.deepEqual(result.diagnostics, expected.diagnostics);
            assert.deepEqual(result.functions, expected.functions);
            assert.deepEqual(result.expressions, expected.expressions);
            assert.deepEqual(result.prepared_wasm, expected.prepared_wasm);
            assert.equal(run(result.prepared_wasm), n);
        } finally {
            fresh.free();
        }
        return result.diagnostics.find((d: { severity: string }) => d.severity === "warning");
    };
    try {
        const first = inspect(7, library);
        assert.ok(first?.secondary.length);
        const note = "// 位置の移動\n";
        const moved = note + library;
        const compile = (lib: string) =>
            session.compile_source_with_vfs_and_profile(path, main(7), files(lib), "debug");
        assert.deepEqual(compile(library), compile(moved));
        assert.equal(stats().compiled_output_cache_hits, 1);
        const shifted = inspect(7, moved);
        assert.equal(shifted.primary.start, first.primary.start + Buffer.byteLength(note));
        assert.equal(shifted.secondary[0].span.start,
            first.secondary[0].span.start + Buffer.byteLength(note));
        const before = stats().typecheck_body_hits;
        assert.deepEqual(inspect(12345, moved), shifted);
        assert.equal(stats().typecheck_body_hits, before + 1);
        const fixed = moved.replace("\\outer: outer", "\\other: other");
        assert.equal(inspect(12345, fixed), undefined);
        assert.equal(stats().typecheck_body_hits, before + 1);
    } finally {
        session.free();
    }
});

test("依存先の非公開関数の変更を反映し、未使用の本体の型エラーも診断する", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    const prepare = (argument: string, body: string, unused: string) => {
        const source = [
            "#entry main", "#target core", "#no_prelude", '#import "./value" as *',
            "fn main %fn void i32 \\void: value " + argument, "",
        ].join("\n");
        const files = {
            "/src/value.nepl": [
                "#no_prelude",
                "fn hidden %fn str i32 \\_: " + body,
                "fn unused %fn str i32 \\_: " + unused,
                "pub fn value %fn str i32 \\s: hidden s", "",
            ].join("\n"),
        };
        const result = session.analyze_and_prepare_with_vfs(path, source, files);
        const fresh = new api.CompilerSession();
        try {
            const expected = fresh.analyze_and_prepare_with_vfs(path, source, files);
            assert.equal(result.ok, expected.ok);
            assert.deepEqual(result.diagnostics, expected.diagnostics);
            assert.deepEqual(result.functions, expected.functions);
            assert.deepEqual(result.expressions, expected.expressions);
            assert.deepEqual(result.prepared_wasm, expected.prepared_wasm);
        } finally {
            fresh.free();
        }
        if (result.ok) return run(result.prepared_wasm);
        assert.equal(result.prepared_wasm, undefined);
        assert.ok(result.diagnostics.length > 0);
        return undefined;
    };
    try {
        assert.equal(prepare('"A"', "7", "12345"), 7);
        assert.equal(prepare('"B"', "7", "12345"), 7);
        const prior = JSON.parse(session.loader_cache_stats_json()).resource_generation;
        assert.equal(prior.dependency_snapshot_hits, 2);
        assert.equal(prior.file_comparisons, 0);
        assert.equal(prepare('"B"', "9", "12345"), 9);
        const current = JSON.parse(session.loader_cache_stats_json()).resource_generation;
        assert.equal(current.dependency_snapshot_hits, prior.dependency_snapshot_hits);
        assert.ok(current.file_comparisons > prior.file_comparisons);
        // 公開宣言、各関数の位置、実行する命令を変えず、未使用の関数だけを不正にする。
        assert.equal(prepare('"B"', "9", "false"), undefined);
        assert.equal(prepare('"C"', "9", "12345"), 9);
        assert.equal(prepare("123", "9", "12345"), undefined);
        assert.equal(prepare('"D"', "8", "12345"), 8);
    } finally {
        session.free();
    }
});

// 配布済みの依存先を再利用した出力と診断を、新しいセッションでのコンパイルと照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { before, test }: typeof import("node:test") = require("node:test");
const { loadCompilerFromDist } = require("./compiler_loader.js");

type Files = Record<string, string>;
interface Analysis {
    ok: boolean;
    prepared_wasm?: Uint8Array<ArrayBuffer>;
    diagnostics: unknown[];
    token_resolution: unknown[];
}
interface Session {
    analyze_semantics_with_vfs(path: string, source: string, files: Files): Analysis;
    analyze_and_prepare_with_vfs(path: string, source: string, files: Files): Analysis;
    compile_source_with_vfs_and_profile(
        path: string, source: string, files: Files, profile: string,
    ): Uint8Array<ArrayBuffer>;
    loader_cache_stats_json(): string;
    set_bundled_analysis_enabled(enabled: boolean): void;
    clear_loader_cache(): void;
    free(): void;
}

let create: () => Session;
before(async () => {
    const dist = process.argv[2] ?? process.env.NEPL_DIST ?? path.join(__dirname, "../dist");
    const { api } = await loadCompilerFromDist(path.resolve(dist));
    create = () => new api.CompilerSession();
});

const entry = "/virtual/main.nepl";
const header = '#entry main\n#target core\n#no_prelude\n#import "core/math/i32/compare" as *\n';
const main = 'fn main %fn void i32 \\void:\n    ';
const source = (body: string) => header + main + body + "\n";
const stats = (session: Session) => JSON.parse(session.loader_cache_stats_json());
const compile = (session: Session, text: string, files: Files = {}, profile = "release", file = entry) =>
    Uint8Array.from(session.compile_source_with_vfs_and_profile(file, text, files, profile));

function result(bytes: Uint8Array<ArrayBuffer>) {
    const instance = new WebAssembly.Instance(new WebAssembly.Module(bytes), {});
    return (instance.exports.main as () => number)();
}

function diagnostic(session: Session, text: string) {
    try {
        compile(session, text);
    } catch (error) {
        return String(error);
    }
    assert.fail("expected an error for the unknown name");
}

test("edited body matches a fresh program and diagnostic at the new UTF-8 position", () => {
    const warm = create();
    try {
        assert.equal(result(compile(warm, source("if eq 1 1 11 0"))), 11);
        const initial = stats(warm);
        assert.equal(initial.loader_entry_edit_stores, 1);
        assert.equal(initial.nepl_meta_artifact_store_entries, 1);
        assert.ok(initial.loader_entry_edit_retained_files > 1);
        for (const value of [12, 12345]) {
            const text = source("if eq 1 1 " + value + " 0");
            const bytes = compile(warm, text);
            const fresh = create();
            try {
                assert.deepEqual(bytes, compile(fresh, text));
                assert.equal(result(bytes), value);
            } finally {
                fresh.free();
            }
        }
        const after = stats(warm);
        assert.equal(after.loader_entry_edit_hits, 2);
        assert.equal(after.loader_entry_edit_stores, 1);
        assert.equal(after.parsed_module_hits, initial.parsed_module_hits);
        const bad = source("// 位置を変更する。\n    unknown_after_edit");
        const fresh = create();
        try {
            const message = diagnostic(warm, bad);
            assert.match(message, /unknown_after_edit/);
            assert.equal(message, diagnostic(fresh, bad));
            assert.equal(stats(warm).loader_entry_edit_hits, 3);
        } finally {
            fresh.free();
        }
        warm.clear_loader_cache();
        assert.equal(stats(warm).loader_entry_edit_retained_files, 0);
        assert.equal(stats(warm).loader_entry_edit_hits, 0);
    } finally {
        warm.free();
    }
});

test("path, profile and source changes invalidate the retained program", () => {
    const session = create();
    try {
        assert.equal(result(compile(session, source("1"))), 1);
        assert.equal(result(compile(session, source("2"), {}, "debug")), 2);
        assert.equal(result(compile(session, source("3"), {}, "debug", "/virtual/other.nepl")), 3);
        assert.equal(stats(session).loader_entry_edit_hits, 0);
        assert.equal(stats(session).loader_entry_edit_stores, 3);
        const override = {
            "/stdlib/core/math/i32/compare.nepl": "pub fn eq %fn i32 fn i32 bool \\x\\y:\n    false\n",
        };
        assert.equal(result(compile(session, source("if eq 1 1 55 0"), override)), 0);
        assert.equal(stats(session).loader_entry_edit_retained_files, 0);
        assert.equal(result(compile(session, source("if eq 1 1 55 0"))), 55);
        const text = header.replace("core/math/i32/compare", "./facade") + main + "answer 1\n";
        const files: Files = {
            "/virtual/facade.nepl": '#import "./hidden" as *\npub fn answer %fn i32 i32 \\x:\n    hidden x\n',
            "/virtual/hidden.nepl": "pub fn hidden %fn i32 i32 \\x:\n    81\n",
            "/virtual/other.nepl": "pub fn answer %fn i32 i32 \\x:\n    83\n",
        };
        assert.equal(result(compile(session, text, files)), 81);
        files["/virtual/hidden.nepl"] = files["/virtual/hidden.nepl"].replace("81", "82");
        assert.equal(result(compile(session, text, files)), 82);
        files["/virtual/facade.nepl"] = '#import pub "./other" as *\n';
        assert.equal(result(compile(session, text, files)), 83);
        assert.equal(stats(session).loader_entry_edit_hits, 0);
        assert.equal(stats(session).loader_entry_edit_retained_overlay_files, 2);
        const edited = text.replace("answer 1", "answer 2");
        files[entry] = edited;
        assert.equal(result(compile(session, edited, files)), 83);
        assert.equal(stats(session).loader_entry_edit_hits, 1);
        session.set_bundled_analysis_enabled(false);
        assert.equal(stats(session).loader_entry_edit_stores, 0);
        assert.equal(result(compile(session, source("300"))), 300);
        assert.equal(result(compile(session, source("301"))), 301);
        assert.equal(stats(session).loader_entry_edit_hits, 1);
    } finally {
        session.free();
    }
});

function prepared(analysis: Analysis) {
    assert.equal(analysis.ok, true, JSON.stringify(analysis.diagnostics));
    assert.ok(analysis.prepared_wasm);
    return result(analysis.prepared_wasm);
}

test("editor and compiler share the entry revision with a VFS copy of the same document", () => {
    const session = create();
    const fresh = create();
    try {
        const first = source("if eq 1 1 1 0");
        const draft = "/virtual/下書き.nepl";
        const files: Files = { [entry]: first, [draft]: "作業中" };
        const initial = session.analyze_semantics_with_vfs(entry, first, files);
        assert.equal(initial.ok, true, JSON.stringify(initial.diagnostics));
        assert.equal(initial.prepared_wasm, undefined);
        const start = stats(session);
        assert.equal(start.loader_entry_edit_retained_overlay_files, 0);
        assert.equal(start.loader_entry_edit_stores, 1);
        assert.equal(start.vfs_path_utf8_bytes, Buffer.byteLength(entry) + Buffer.byteLength(draft));
        assert.equal(start.vfs_source_utf8_bytes, 0);
        assert.equal(start.vfs_source_transfers, 0);
        const next = source("if eq 1 1 24 0");
        files[entry] = next;
        assert.equal(prepared(session.analyze_and_prepare_with_vfs(entry, next, files)), 24);
        const changed = source("if eq 1 1 255 0");
        files[entry] = changed;
        files[draft] = "次の編集";
        assert.equal(result(compile(session, changed, files, "debug")), 255);
        const bad = source("// 日本語のコメント\n    absent_after_edit");
        files[entry] = bad;
        const warm = session.analyze_and_prepare_with_vfs(entry, bad, files);
        const cold = fresh.analyze_and_prepare_with_vfs(entry, bad, files);
        assert.equal(warm.ok, false);
        assert.equal(warm.prepared_wasm, undefined);
        assert.ok(warm.diagnostics.length > 0);
        assert.deepEqual(warm.diagnostics, cold.diagnostics);
        assert.deepEqual(warm.token_resolution, cold.token_resolution);
        assert.equal(stats(session).loader_entry_edit_hits, 3);
        assert.equal(stats(session).vfs_source_utf8_bytes, 0);
        assert.equal(stats(session).vfs_source_transfers, 0);
        files["/stdlib/core/math/i32/compare.nepl"] =
            "pub fn eq %fn i32 fn i32 bool \\x\\y:\n    false\n";
        files[entry] = next;
        assert.equal(prepared(session.analyze_and_prepare_with_vfs(entry, next, files)), 0);
        assert.equal(stats(session).loader_entry_edit_retained_files, 0);
        assert.equal(stats(session).loader_entry_edit_hits, 3);
        assert.ok(stats(session).vfs_source_utf8_bytes > 0);
        session.clear_loader_cache();
        assert.equal(stats(session).vfs_path_utf8_bytes, 0);
        assert.equal(stats(session).vfs_source_utf8_bytes, 0);
        assert.equal(stats(session).vfs_source_transfers, 0);
    } finally {
        session.free();
        fresh.free();
    }
});

test("the editor reads each VFS property once and invalidates a changed or missing reexport", () => {
    const session = create();
    const dependency = "/virtual/answer.nepl";
    // 依存先は同じ UTF-8 長とし、内部での読込回数に依存せず転送量を検査する。
    const bytes = 128;
    const dependencyText = (text: string) => {
        const prefix = text + "// 計測用の注釈 ";
        return prefix + "a".repeat(bytes - Buffer.byteLength(prefix));
    };
    const answer = (expression: string) =>
        dependencyText("pub fn answer %fn i32 i32 \\x:\n    " + expression + "\n");
    const entryText = (value: number) =>
        header.replace("core/math/i32/compare", "./facade") + main + "answer " + value + "\n";
    let body = answer("x");
    let reads = 0;
    const files: Files = {
        "/virtual/facade.nepl": dependencyText('#import pub "./answer" as *\n'),
        get [dependency]() {
            reads++;
            return body;
        },
    };
    const analyze = (value: number) => {
        const text = entryText(value);
        files[entry] = text;
        return session.analyze_and_prepare_with_vfs(entry, text, files);
    };
    try {
        assert.equal(prepared(analyze(1)), 1);
        const first = stats(session);
        assert.equal(first.vfs_source_transfers, 2);
        assert.equal(first.vfs_source_utf8_bytes, bytes * first.vfs_source_transfers);
        assert.equal(prepared(analyze(2)), 2);
        assert.equal(stats(session).vfs_source_transfers, first.vfs_source_transfers);
        assert.equal(stats(session).vfs_source_utf8_bytes, first.vfs_source_utf8_bytes);
        assert.equal(stats(session).loader_entry_edit_retained_overlay_files, 2);
        assert.equal(stats(session).loader_entry_edit_hits, 1);
        body = answer("42");
        assert.equal(prepared(analyze(3)), 42);
        assert.equal(reads, 3);
        const revised = stats(session);
        assert.equal(revised.vfs_source_transfers, 4);
        assert.equal(revised.vfs_source_utf8_bytes, bytes * revised.vfs_source_transfers);
        assert.equal(stats(session).loader_entry_edit_hits, 1);
        delete files[dependency];
        const missing = analyze(4);
        assert.equal(missing.ok, false);
        assert.equal(missing.prepared_wasm, undefined);
        assert.ok(missing.diagnostics.length > 0);
        assert.equal(stats(session).loader_entry_edit_retained_files, 0);

        const alias = "/virtual/./answer.nepl";
        files[dependency] = answer("43");
        assert.equal(prepared(analyze(5)), 43);
        files[alias] = answer("44");
        assert.equal(prepared(analyze(6)), 44);
        assert.equal(stats(session).loader_entry_edit_hits, 1);
        delete files[dependency];
        assert.equal(prepared(analyze(7)), 44);
        assert.equal(stats(session).loader_entry_edit_hits, 2);
        files[dependency] = answer("43");
        assert.equal(prepared(analyze(8)), 43);
        assert.equal(stats(session).loader_entry_edit_hits, 2);
    } finally {
        session.free();
    }
});

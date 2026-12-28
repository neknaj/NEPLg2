import { strict as assert } from "node:assert";
import { createRequire } from "node:module";
import { test } from "node:test";

const require = createRequire(import.meta.url);
const { loadCompilerFromCandidates } = require("./compiler_loader.js");
const { candidateDistDirs } = require("./util_paths.js");

const path = "/src/main.nepl";
const dependency = "/src/value.nepl";
const source = `#entry main
#target core
#no_prelude
#import "./value" as *
fn main %fn void i32 \\void:
    value
`;
const value = (n: number) => `//: 定数を返す。\npub fn value %fn void i32 \\void: ${n}\n`;

async function createCompiler() {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    return {
        stats: () => JSON.parse(session.loader_cache_stats_json()),
        compile: (vfs: object, text = source, profile = "debug", testing = false, entry = path) =>
            session.compile_source_with_vfs_and_profile_test_mode(entry, text, vfs, profile, testing),
        emit: (vfs: object, text = source, emit = "wasm", attach = false) =>
            session.compile_outputs_with_vfs(path, text, vfs, emit, attach),
        clear: () => session.clear_loader_cache(),
        free: () => session.free(),
    };
}

function run(bytes: Uint8Array<ArrayBuffer>) {
    return (new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports.main as () => number)();
}

test("完全一致の検索は全候補で字句解析を省き、返却したバイト列の変更を隔離する", async () => {
    const c = await createCompiler();
    try {
        const files = { [dependency]: value(7), [path]: source, "/unused.nepl": "?" };
        const first = c.compile(files);
        assert.equal(run(first), 7);
        assert.equal(c.stats().compiled_output_cache_key_lexed_sources, 0);
        first.fill(0);
        const other = { ...files, [dependency]: value(23) };
        assert.equal(run(c.compile(other)), 23);
        const before = c.stats();
        const reordered = { "/unused.nepl": "?", [path]: source, [dependency]: value(23) };
        const emitted = c.emit(reordered).wasm;
        assert.equal(run(emitted), 23);
        emitted.fill(0);
        assert.equal(run(c.compile(other)), 23);
        assert.equal(run(c.emit(files).wasm), 7);
        const after = c.stats();
        assert.equal(after.compiled_output_cache_exact_hits, 3);
        assert.equal(after.compiled_output_cache_hits, 3);
        assert.equal(after.compiled_output_cache_stores, 2);
        assert.equal(after.compiled_output_cache_key_lexed_sources, before.compiled_output_cache_key_lexed_sources);
        assert.equal(after.nepl_meta_artifact_store_stores, before.nepl_meta_artifact_store_stores);
        assert.equal(after.compile_stage_timing_status, "cache_hit");
        assert.deepEqual(after.compile_stage_timings, []);
        c.clear();
        assert.equal(c.stats().compiled_output_cache_exact_hits, 0);
        assert.equal(c.stats().compiled_output_cache_key_lexed_sources, 0);
        assert.equal(run(c.compile(files)), 7);
        assert.equal(c.stats().compile_stage_timing_status, "compiled");
    } finally {
        c.free();
    }
});

test("コメントの変更は該当ファイルだけで正規化し、字句エラーと字下げを区別する", async () => {
    const c = await createCompiler();
    try {
        const files = { [dependency]: value(7), [path]: source };
        const commented = "// 最新の本文\n" + source;
        assert.equal(run(c.compile(files)), 7);
        assert.equal(run(c.compile(files, commented)), 7);
        assert.equal(c.stats().compiled_output_cache_key_lexed_sources, 2);
        assert.equal(c.stats().compiled_output_cache_exact_hits, 0);
        assert.equal(run(c.compile(files, commented)), 7);
        assert.equal(c.stats().compiled_output_cache_exact_hits, 1);
        files[dependency] = value(7).replace("定数", "整数");
        assert.equal(run(c.compile(files, commented)), 7);
        assert.equal(c.stats().compiled_output_cache_key_lexed_sources, 4);
        assert.equal(c.stats().compiled_output_cache_stores, 1);
        assert.equal(c.stats().compiled_output_cache_hits, 3);
        assert.throws(() => c.compile(files, source.replace("    value", "    ?value")));
        assert.throws(() => c.compile(files, source.replace("    value", "value")));
        assert.throws(() => c.compile({ [path]: source }));
        assert.equal(c.stats().compiled_output_cache_stores, 1);
        assert.equal(c.stats().compile_stage_timing_status, "failed");
        assert.equal(run(c.compile(files, commented)), 7);
        files[path] = source.replace("    value", "    0");
        assert.equal(run(c.compile(files, commented)), 7);
        assert.equal(c.stats().compiled_output_cache_stores, 2);
    } finally {
        c.free();
    }
});

test("字句の隣接と文書コメントの位置を変えた入力には新規セッションと同じ構文診断を返す", async () => {
    const c = await createCompiler();
    const fresh = await createCompiler();
    const valid = [
        "#entry main", "#target core", "#no_prelude",
        "fn identity <.T> %fn .T .T \\x: x",
        "trait Show:",
        "    fn show %fn Self i32 \\x: 0",
        "fn main %fn void i32 \\void: identity<i32> 7", "",
    ].join("\n");
    const rejected = (compile: () => unknown) => {
        let diagnostic = "";
        assert.throws(compile, (error: unknown) => {
            diagnostic = String(error);
            return diagnostic.length > 0;
        });
        return diagnostic;
    };
    try {
        assert.equal(run(c.compile({}, valid)), 7);
        for (const edit of [
            valid.replace("<.T>", "<. T>"),
            valid.replace("identity<i32>", "identity <i32>"),
            valid.replace("fn main", "    //: 後続のメソッドがない\nfn main"),
        ]) {
            const expected = rejected(() => fresh.compile({}, edit));
            assert.equal(rejected(() => c.compile({}, edit)), expected);
            assert.equal(c.stats().compiled_output_cache_hits, 0);
        }

        const library = "fn identity <.T> %fn .T .T \\x: x\npub fn value %fn void i32 \\void: identity 7\n";
        assert.equal(run(c.compile({ [dependency]: library })), 7);
        const files = { [dependency]: library.replace("<.T>", "<. T>") };
        const expected = rejected(() => fresh.compile(files));
        assert.equal(rejected(() => c.compile(files)), expected);
        assert.equal(c.stats().compiled_output_cache_hits, 0);
        assert.equal(c.stats().compiled_output_cache_stores, 2);
    } finally {
        fresh.free();
        c.free();
    }
});

test("VFS は要求ごとに一度だけ読み、同じパスを表すキーは最後の値を採用する", async () => {
    const c = await createCompiler();
    try {
        let reads = 0;
        const files = { get [dependency]() { return value(++reads === 1 ? 7 : 23); } };
        assert.equal(run(c.compile(files)), 7);
        assert.equal(reads, 1);
        assert.equal(run(c.compile(files)), 23);
        assert.equal(reads, 2);
        const alias = "/src/./value.nepl";
        assert.equal(run(c.compile({ [dependency]: value(7), [alias]: value(23) })), 23);
        assert.equal(run(c.compile({ [alias]: value(23), [dependency]: value(7) })), 7);
        assert.equal(c.stats().compiled_output_cache_stores, 4);
        assert.equal(run(c.compile({ [dependency]: value(7), "": value(61) })), 7);
        assert.equal(c.stats().compiled_output_cache_exact_hits, 1);
    } finally {
        c.free();
    }
});

test("先頭のコメントで局所関数の位置が変わったときも WAT の注釈が新規セッションと一致する", async () => {
    const c = await createCompiler();
    const fresh = await createCompiler();
    const program = [
        "#entry main", "#target core", "#no_prelude",
        "fn main %fn void i32 \\void:",
        "    fn local %fn void i32 \\void: 7",
        "    local", "",
    ].join("\n");
    try {
        const original = c.emit({}, program, "wat").wat;
        const edited = "// 位置の変化\n" + program;
        const expected = fresh.emit({}, edited, "wat").wat;
        assert.notEqual(original, expected);
        assert.equal(c.emit({}, edited, "wat").wat, expected);
        assert.equal(c.emit({}, edited, "wat").wat, expected);
        const stats = c.stats();
        assert.equal(stats.compiled_output_cache_stores, 2);
        assert.equal(stats.compiled_output_cache_hits, 1);
        assert.equal(stats.compiled_output_cache_exact_hits, 1);
    } finally {
        fresh.free();
        c.free();
    }
});

for (const { kind, marker, body } of [
    {
        kind: "無名関数",
        marker: "\\x:",
        body: [
            "fn main %fn void i32 \\void:",
            "    let first apply 0 \\x:",
            "        1",
            "    apply first \\x:",
            "        x",
            "fn apply %fn i32 fn fn i32 i32 i32 \\arg\\f:",
            "    f arg",
        ],
    },
    {
        kind: "同名の局所関数",
        marker: "local %",
        body: [
            "fn a %fn i32 i32 \\v:",
            "    fn local %fn i32 i32 \\x: 1",
            "    local v",
            "fn b %fn i32 i32 \\v:",
            "    fn local %fn i32 i32 \\x: x",
            "    local v",
            "fn main %fn void i32 \\void:",
            "    b a 0",
        ],
    },
]) {
    const program = ["#entry main", "#target core", "#no_prelude", ...body, ""].join("\n");
    const edited = "// " + "a".repeat(40) + "\n" + program;
    for (const format of ["wasm", "wat-min"]) {
        test(kind + "の位置の桁が変わっても " + format + " は新規セッションと一致する", async () => {
            const c = await createCompiler();
            const fresh = await createCompiler();
            try {
                const first = program.indexOf(marker);
                assert.ok(first >= 0 && first < 100 && program.lastIndexOf(marker) >= 100);
                assert.ok(edited.indexOf(marker) >= 100);
                if (format === "wasm") {
                    const original = c.compile({}, program);
                    const expected = fresh.compile({}, edited);
                    const actual = c.compile({}, edited);
                    assert.equal(run(actual), 1);
                    assert.equal(run(expected), 1);
                    const names = (bytes: Uint8Array<ArrayBuffer>) =>
                        WebAssembly.Module.customSections(new WebAssembly.Module(bytes), "name");
                    assert.deepEqual(names(actual), names(expected));
                    assert.deepEqual(actual, expected);
                    assert.deepEqual(original, expected);
                } else {
                    const original = c.emit({}, program, format)[format];
                    const expected = fresh.emit({}, edited, format)[format];
                    assert.equal(c.emit({}, edited, format)[format], expected);
                    assert.equal(original, expected);
                }
                assert.equal(c.stats().compiled_output_cache_stores, 1);
                assert.equal(c.stats().compiled_output_cache_hits, 1);
                assert.equal(c.stats().compiled_output_cache_exact_hits, 0);
            } finally {
                fresh.free();
                c.free();
            }
        });
    }
}

test("呼び出し位置を返す Wasm はコメント編集後のバイト位置を使う", async () => {
    const c = await createCompiler();
    const fresh = await createCompiler();
    const decl = [
        "struct Position:",
        "    file %i32",
        "    start %i32",
        "    end %i32",
        "fn capture %fn void Position \\void:",
        '    #intrinsic "callsite_span" <Position>',
        "pub fn value %fn void i32 \\void:",
        "    let location capture",
        "    location.start", "",
    ].join("\n");
    const program = "#no_prelude\n" + decl;
    const edited = "// 日本語\n" + program;
    const byteOffset = (text: string) => Buffer.byteLength(text.slice(0, text.indexOf("#intrinsic")));
    try {
        const before = c.compile({ [dependency]: program });
        const expected = fresh.compile({ [dependency]: edited });
        const actual = c.compile({ [dependency]: edited });
        assert.equal(run(before), byteOffset(program));
        assert.equal(run(expected), byteOffset(edited));
        assert.equal(run(actual), byteOffset(edited));
        assert.deepEqual(actual, expected);
        assert.equal(c.stats().compiled_output_cache_stores, 2);
        assert.equal(c.stats().compiled_output_cache_hits, 0);
        assert.deepEqual(c.compile({ [dependency]: edited }), expected);
        assert.equal(c.stats().compiled_output_cache_exact_hits, 1);
    } finally {
        fresh.free();
        c.free();
    }
});

test("別名から起動する場合も Wasm の公開名に宣言位置を含めない", async () => {
    const c = await createCompiler();
    const fresh = await createCompiler();
    const program = [
        "#entry main", "#target core", "#no_prelude", '#import "./value" as lib',
        "fn start %fn void i32 \\void: 7",
        "fn main start;", "",
    ].join("\n");
    const imported = "#no_prelude\npub fn start %fn void i32 \\void: 9\n";
    const edited = "// 注記\n" + program;
    const files = { [dependency]: "// 依存先\n" + imported };
    const exported = (bytes: Uint8Array<ArrayBuffer>) =>
        WebAssembly.Module.exports(new WebAssembly.Module(bytes));
    try {
        const original = c.compile({ [dependency]: imported }, program);
        const actual = c.compile(files, edited);
        const expected = fresh.compile(files, edited);
        assert.equal(run(actual), 7);
        assert.equal(run(expected), 7);
        assert.deepEqual(exported(actual), exported(expected));
        assert.deepEqual(actual, expected);
        assert.deepEqual(original, expected);
    } finally {
        fresh.free();
        c.free();
    }
});

test("起動関数と関数の別名は修飾を要する他モジュールの定義を直接参照できない", async () => {
    const c = await createCompiler();
    const files = { [dependency]: "#no_prelude\npub fn start %fn void i32 \\void: 9\n" };
    const header = '#target core\n#no_prelude\n#import "./value" as lib\n';
    try {
        assert.throws(() => c.compile(files, "#entry main\n" + header + "fn main start;\n"));
        assert.throws(() => c.compile(files, "#entry start\n" + header));
        const local = "#entry start\n" + header + "fn start %fn void i32 \\void: 7\n";
        assert.equal(run(c.compile(files, local)), 7);
    } finally {
        c.free();
    }
});

test("設定、WAT の注釈、添付する本文、古い成果物の削除を区別する", async () => {
    const c = await createCompiler();
    try {
        const files = { [dependency]: value(7) };
        c.compile(files);
        c.compile(files, source, "release");
        c.compile(files, source, "debug", true);
        c.compile(files, source, "debug", false, "/src/another.nepl");
        assert.equal(c.stats().compiled_output_cache_stores, 4);
        assert.ok(c.emit(files, source, "wat").wat);
        const edited = "// 現在の本文\n" + source;
        assert.match(c.emit(files, edited, "wat", true).wat, /現在の本文/);
        assert.match(c.emit(files, edited, "wat-min", true)["wat-min"], /現在の本文/);
        assert.equal(c.stats().compiled_output_cache_stores, 6);
        c.clear();
        for (let n = 1; n <= 8; ++n) {
            assert.equal(run(c.compile({ [dependency]: value(n) })), n);
        }
        assert.equal(run(c.compile({ [dependency]: value(1) })), 1);
        assert.equal(run(c.compile({ [dependency]: value(9) })), 9);
        assert.equal(run(c.compile({ [dependency]: value(1) })), 1);
        assert.equal(c.stats().compiled_output_cache_stores, 10);
        assert.equal(c.stats().compiled_output_cache_exact_hits, 1);
    } finally {
        c.free();
    }
});

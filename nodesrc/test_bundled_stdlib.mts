import { strict as assert } from "node:assert";
import { createRequire } from "node:module";
import { test } from "node:test";

const require = createRequire(import.meta.url);
const { candidateDistDirs } = require("./util_paths.js");
const { loadCompilerFromCandidates } = require("./compiler_loader.js");
const path = "/work/main.nepl";

function program(module: string, body: string) {
    return `#entry main
#target core
#no_prelude
#import "${module}" as *
fn main %fn void i32 \\void:
    ${body}
`;
}

async function session() {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const compiler = new api.CompilerSession();
    return {
        stats: () => JSON.parse(compiler.loader_cache_stats_json()),
        compile: (source: string, files = {}) => Uint8Array.from(
            compiler.compile_source_with_vfs_and_profile(path, source, files, "debug") as Uint8Array),
        prepare: (source: string, files = {}) => compiler.analyze_and_prepare_with_vfs(path, source, files),
        enable: (enabled: boolean) => compiler.set_bundled_analysis_enabled(enabled),
        clear: () => compiler.clear_loader_cache(),
        free: () => compiler.free(),
    };
}

function run(bytes: Uint8Array<ArrayBuffer>) {
    const module = new WebAssembly.Module(bytes);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    return (new WebAssembly.Instance(module).exports.main as () => number)();
}

test("同梱した構文木からの復元とソースのみの解析で実行結果と Wasm が一致する", async t => {
    const compiler = await session();
    try {
        for (const [name, source, expected] of [
            ["整数の比較", program("core/traits/eq", "if eq 7 7 1 0"), 1],
            ["部分文字列", program("alloc/string", 'len str_slice "AあB" 1 4'), 3],
        ] as const) {
            compiler.clear();
            const bundled = compiler.compile(source);
            const a = compiler.stats().bundled_analysis;
            assert.ok(a.enabled && a.bytes > 0 && a.outlines > 0 && a.modules > 0, JSON.stringify(a));
            assert.equal(a.parsed, 1);
            assert.equal(run(bundled), expected);
            compiler.enable(false);
            assert.equal(compiler.stats().bundled_analysis.modules, 0);
            const plain = compiler.compile(source);
            const b = compiler.stats().bundled_analysis;
            assert.equal(b.enabled, false);
            assert.equal(b.modules, 0);
            assert.equal(b.outlines, 0);
            assert.equal(b.parsed, a.modules + 1);
            assert.deepEqual(plain, bundled);
            assert.equal(run(plain), expected);
            t.diagnostic(`${name}　復元 ${a.modules} 件、構文解析 ${a.parsed} 件。ソースのみの場合は ${b.parsed} 件。`);
            compiler.enable(true);
        }
    } finally {
        compiler.free();
    }
});

test("利用者の編集、標準ライブラリの上書き、誤った型をセッション内で区別する", async () => {
    const compiler = await session();
    const original = program("core/math/i32", "add 1 2");
    const edited = original.replace("add 1 2", "add 1 7");
    const overlay = { "/stdlib/core/math/i32.nepl": "#no_prelude\npub fn add %fn i32 fn i32 i32 \\a\\b: 37\n" };
    try {
        assert.equal(run(compiler.compile(original)), 3);
        const first = compiler.stats();
        assert.ok(first.bundled_analysis.modules > 0);
        assert.equal(run(compiler.compile(edited)), 8);
        const next = compiler.stats();
        assert.ok(next.parsed_module_hits > first.parsed_module_hits);
        assert.equal(next.bundled_analysis.parsed, first.bundled_analysis.parsed + 1);
        assert.equal(next.bundled_analysis.modules, first.bundled_analysis.modules);
        assert.equal(run(compiler.compile(edited, overlay)), 37);
        assert.equal(run(compiler.compile(edited)), 8);
        const invalid = edited.replace("add 1 7", "add 1 true");
        compiler.clear();
        const bundled = compiler.prepare(invalid);
        assert.equal(bundled.ok, false);
        assert.equal(bundled.prepared_wasm, undefined);
        assert.ok(compiler.stats().bundled_analysis.modules > 0);
        compiler.enable(false);
        const plain = compiler.prepare(invalid);
        assert.equal(plain.ok, false);
        assert.equal(plain.prepared_wasm, undefined);
        assert.ok(bundled.diagnostics.length > 0);
        assert.deepEqual(plain.diagnostics, bundled.diagnostics);
        assert.equal(compiler.stats().bundled_analysis.modules, 0);
    } finally {
        compiler.free();
    }
});

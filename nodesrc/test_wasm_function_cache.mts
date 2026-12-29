import { strict as assert } from "node:assert";
import { createRequire } from "node:module";
import { test } from "node:test";

const require = createRequire(import.meta.url);
const { candidateDistDirs } = require("./util_paths.js");
const { loadCompilerFromCandidates } = require("./compiler_loader.js");
const { run }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const path = "/src/main.nepl";
type Files = Record<string, string>;
type Bytes = Uint8Array<ArrayBuffer>;
type Stats = { builds: number; emitted: number; reused: number; bytes: number; exact: number };

async function createCompiler() {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const session = new api.CompilerSession();
    const compile = (source: string, files: Files = {}): Bytes =>
        session.compile_source_with_vfs_and_profile(path, source, files, "release");
    const compare = (source: string, files: Files = {}) => {
        const bytes = compile(source, files);
        const fresh = new api.CompilerSession();
        try {
            const expected = fresh.compile_source_with_vfs_and_profile(path, source, files, "release");
            assert.deepEqual(bytes, expected);
        } finally {
            fresh.free();
        }
        return bytes;
    };
    const stats = (): Stats => {
        const data = JSON.parse(session.loader_cache_stats_json());
        return {
            builds: data.wasm_code_builds,
            emitted: data.wasm_code_emitted_functions,
            reused: data.wasm_code_reused_functions,
            bytes: data.wasm_code_reused_bytes,
            exact: data.compiled_output_cache_exact_hits,
        };
    };
    const bodies = () => {
        const data = JSON.parse(session.loader_cache_stats_json());
        return {
            hits: data.typecheck_body_hits,
            stores: data.typecheck_body_stores,
            checked: data.typecheck_body_checked_functions,
            reused: data.typecheck_body_reused_functions,
            retained: data.typecheck_body_retained_functions,
        };
    };
    return { compile, compare, stats, bodies, clear: () => session.clear_loader_cache(), free: () => session.free() };
}

// 同じ数の関数を生成する編集では、再利用した関数と新たに生成した関数の和が一定である。
function checkEdit(first: Stats, next: Stats, count: number, emitted: number) {
    assert.equal(next.builds, first.builds + 1);
    assert.equal(next.exact, first.exact);
    assert.equal(next.emitted - first.emitted, emitted);
    assert.equal(next.reused - first.reused, count - emitted);
    if (count > emitted) assert.ok(next.bytes > first.bytes);
    else assert.equal(next.bytes, first.bytes);
}

function value(bytes: Bytes) {
    return (new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports.main as () => number)();
}

test("標準出力の文字列を編集すると関数本体を再利用し、完全一致では生成処理を省く", async () => {
    const compiler = await createCompiler();
    const source = [
        "#entry main", "#target std", '#import "std/stdio" as *',
        "fn main %impure fn void unit \\void:", '    println "Hello World!"', "",
    ].join("\n");
    const output = (bytes: Bytes) => run(new WebAssembly.Module(bytes), ({ fd, bytes }) => {
        assert.equal(fd, 1);
        return { count: bytes.length };
    }).output;
    try {
        const first = compiler.compare(source);
        assert.equal(output(first), "Hello World!\n");
        const cold = compiler.stats();
        const initial = compiler.bodies();
        assert.equal(initial.stores, 1);
        assert.equal(initial.hits, 0);
        assert.equal(initial.reused, 0);
        assert.ok(initial.checked > 1 && initial.retained > 0);
        assert.ok(cold.emitted > 1);
        assert.deepEqual(cold, { builds: 1, emitted: cold.emitted, reused: 0, bytes: 0, exact: 0 });

        const edit = source.replace("World!", "World?");
        const changed = compiler.compare(edit);
        assert.notDeepEqual(changed, first);
        assert.equal(output(changed), "Hello World?\n");
        const after = compiler.stats();
        const editBodies = compiler.bodies();
        assert.equal(editBodies.hits, 1);
        assert.equal(editBodies.stores, initial.stores);
        assert.equal(editBodies.checked - initial.checked, 1);
        assert.equal(editBodies.reused, initial.checked - 1);
        assert.equal(editBodies.retained, initial.retained);
        const emitted = after.emitted - cold.emitted;
        assert.ok(emitted === 0 || emitted === 1);
        checkEdit(cold, after, cold.emitted, emitted);

        assert.deepEqual(compiler.compile(edit), changed);
        assert.deepEqual(compiler.stats(), { ...after, exact: after.exact + 1 });
        assert.deepEqual(compiler.bodies(), editBodies);
        const longer = edit.replace("Hello World?", "こんにちは世界!");
        assert.equal(output(compiler.compare(longer)), "こんにちは世界!\n");
        const afterLonger = compiler.bodies();
        assert.equal(afterLonger.hits, 2);
        assert.equal(afterLonger.checked - editBodies.checked, 1);
        assert.equal(afterLonger.reused - editBodies.reused, initial.checked - 1);
        compiler.clear();
        assert.deepEqual(compiler.bodies(), { hits: 0, stores: 0, checked: 0, reused: 0, retained: 0 });
        assert.deepEqual(compiler.stats(), { builds: 0, emitted: 0, reused: 0, bytes: 0, exact: 0 });
    } finally {
        compiler.free();
    }
});

test("依存先の編集は変更した関数だけを再生成し、型検査の失敗は検証済みの本体を保持する", async () => {
    const compiler = await createCompiler();
    const source = [
        "#entry main", "#target core", "#no_prelude", '#import "./value" as *',
        "fn main %fn void i32 \\void: value 4", "",
    ].join("\n");
    const files = (body: string) => ({
        "/src/value.nepl": "#no_prelude\npub fn value %fn i32 i32 \\_: " + body + "\n",
    });
    try {
        assert.equal(value(compiler.compare(source, files("7"))), 7);
        const cold = compiler.stats();
        assert.equal(cold.emitted, 2);
        assert.throws(() => compiler.compile(source, files("false")));
        assert.deepEqual(compiler.stats(), cold);
        assert.equal(value(compiler.compare(source, files("9"))), 9);
        checkEdit(cold, compiler.stats(), cold.emitted, 1);
    } finally {
        compiler.free();
    }
});

test("同名の関数値を引数型で選択し、間接呼び出し先の編集と宣言順の変更を反映する", async () => {
    const compiler = await createCompiler();
    const program = (n: number, flag: string, reverse: boolean) => {
        const declarations = ["fn pick %fn i32 i32 \\_: " + n, "fn pick %fn bool bool \\x: " + flag];
        if (reverse) declarations.reverse();
        return [
            "#entry main", "#target core", "#no_prelude",
            ...declarations,
            "fn select %fn fn i32 i32 i32 \\f: f 5",
            "fn enabled %fn fn bool bool bool \\f: f true",
            "fn main %fn void i32 \\void:",
            "    let ok enabled @pick",
            "    if ok select @pick 3", "",
        ].join("\n");
    };
    try {
        assert.equal(value(compiler.compare(program(17, "x", false))), 17);
        const cold = compiler.stats();
        assert.ok(cold.emitted >= 5);
        assert.equal(value(compiler.compare(program(29, "x", false))), 29);
        checkEdit(cold, compiler.stats(), cold.emitted, 1);
        assert.equal(value(compiler.compare(program(29, "false", false))), 3);
        assert.equal(value(compiler.compare(program(29, "false", true))), 3);
        assert.equal(value(compiler.compare(program(29, "x", true))), 29);
    } finally {
        compiler.free();
    }
});

test("外部関数を関数値で渡す場合、編集後に到達する import だけを参照する", async () => {
    const compiler = await createCompiler();
    const source = [
        "#entry main", "#target wasm", "#no_prelude",
        '#extern "env" "first" fn left %impure fn i32 i32',
        '#extern "env" "other" fn next %impure fn i32 i32',
        "fn main %impure fn void i32 \\void:",
        "    let f @left",
        "    f 42", "",
    ].join("\n");
    try {
        for (const [name, field, answer] of [["left", "first", 17], ["next", "other", 29]] as const) {
            const module = new WebAssembly.Module(compiler.compare(source.replace("@left", "@" + name)));
            assert.deepEqual(WebAssembly.Module.imports(module), [{ module: "env", name: field, kind: "function" }]);
            const calls: number[] = [];
            const { exports } = new WebAssembly.Instance(module, {
                env: { [field]: (n: number) => { calls.push(n); return answer; } },
            });
            assert.equal((exports.main as () => number)(), answer);
            assert.deepEqual(calls, [42]);
        }
    } finally {
        compiler.free();
    }
});

test("複数の関数があるファイルの末尾を編集すると、依存先の型検査結果だけを再利用する", async () => {
    const compiler = await createCompiler();
    const source = [
        "#entry main", "#target core", "#no_prelude", '#import "./value" as *',
        "fn first %fn void i32 \\void: 2",
        "fn main %fn void i32 \\void: value 4", "",
    ].join("\n");
    const files = { "/src/value.nepl": "#no_prelude\npub fn value %fn i32 i32 \\x: x\n" };
    try {
        assert.equal(value(compiler.compare(source, files)), 4);
        const before = compiler.bodies();
        assert.equal(value(compiler.compare(source.replace("value 4", "value 52"), files)), 52);
        const after = compiler.bodies();
        assert.equal(after.hits - before.hits, 1);
        assert.equal(after.reused - before.reused, 1);
        assert.equal(after.checked - before.checked, 2);
        assert.equal(after.stores, before.stores);
    } finally {
        compiler.free();
    }
});

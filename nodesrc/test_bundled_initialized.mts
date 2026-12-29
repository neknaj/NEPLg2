import { strict as assert } from "node:assert";
import { createRequire } from "node:module";
import { test } from "node:test";

const require = createRequire(import.meta.url);
const { candidateDistDirs } = require("./util_paths.js");
const { loadCompilerFromCandidates } = require("./compiler_loader.js");
const { run }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const expectChecks = process.env.NEPL_NO_BUNDLED_STDLIB_ANALYSIS === undefined;

const examples = [
    {
        name: "標準出力",
        checkedBody: true,
        source: String.raw`#entry main
#target std
#import "std/stdio/print" as *
fn main %impure fn void i32 \void:
    print "雪="
    println -2147483648
    0
`,
        output: "雪=-2147483648\n",
        result: 0,
    },
    {
        name: "真偽値",
        checkedBody: true,
        source: String.raw`#entry main
#target std
#import "core/math/bool" as *
fn main %fn void i32 \void:
    if ne false true 17 0
`,
        output: "",
        result: 17,
    },
    {
        name: "整数",
        checkedBody: false,
        source: String.raw`#entry main
#target std
#import "core/math/i32/arith" as *
fn main %fn void i32 \void:
    add 19 23
`,
        output: "",
        result: 42,
    },
    {
        name: "領域の整列",
        checkedBody: true,
        source: String.raw`#entry main
#target std
#import "core/mem/layout" as *
fn main %fn void i32 \void:
    align8 19
`,
        output: "",
        result: 24,
    },
];

test("初回コンパイルで検査済みの依存先だけを再利用し、出力と Wasm を保存する", async t => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    function compile(profile: string, source: string, enabled: boolean, files = {}) {
        const session = new api.CompilerSession();
        try {
            if (!enabled) session.set_bundled_analysis_enabled(false);
            const bytes = Uint8Array.from(session.compile_source_with_vfs_and_profile(
                "/main.nepl", source, files, profile,
            ) as Uint8Array);
            return { bytes, stats: JSON.parse(session.loader_cache_stats_json()) };
        } finally {
            session.free();
        }
    }
    for (const profile of ["debug", "release"]) {
        for (const { name, source, output, result, checkedBody } of examples) {
            const bundled = compile(profile, source, true);
            const plain = compile(profile, source, false);
            assert.deepEqual(bundled.bytes, plain.bytes, name);
            const actual = run(new WebAssembly.Module(bundled.bytes), ({ fd, bytes }) => {
                assert.equal(fd, 1);
                return { count: Math.min(2, bytes.length) };
            });
            assert.equal(actual.output, output, name);
            assert.equal(actual.result, result, name);
            const hits = bundled.stats.resource_initialized_bundled_functions;
            const stats = bundled.stats;
            assert.equal(stats.bundled_check_debug_bytes > 0, expectChecks);
            assert.equal(stats.bundled_check_release_bytes > 0, expectChecks);
            assert.equal(stats.bundled_check_bytes, stats.bundled_check_debug_bytes + stats.bundled_check_release_bytes);
            assert.equal(hits > 0, expectChecks, name);
            if (checkedBody) {
                assert.equal(bundled.stats.resource_initialized_bundled_ops > 0, expectChecks, name);
            }
            assert.equal(plain.stats.resource_initialized_bundled_functions, 0, name);
            assert.ok(bundled.stats.resource_initialized_function_checks > 0, name);
            assert.equal(bundled.stats.resource_initialized_function_checks + hits,
                plain.stats.resource_initialized_function_checks, name);
            assert.equal(bundled.stats.resource_owner_obligation_function_checks,
                plain.stats.resource_owner_obligation_function_checks, name);
            t.diagnostic(`${profile} の ${name}の初期化検査で ${hits} 関数、${bundled.stats.resource_initialized_bundled_ops} 命令を再利用した。`);
        }
        const overridden = compile(profile, examples[2].source, true, {
            "/stdlib/core/math/i32/arith.nepl":
                String.raw`pub fn add %fn i32 fn i32 i32 \a\b: a
`,
        });
        assert.equal(overridden.stats.stdlib_override_bypasses, 1);
        assert.equal(overridden.stats.resource_initialized_bundled_functions, 0);
        assert.equal(run(new WebAssembly.Module(overridden.bytes), () => ({ errno: 1 })).result, 19);
    }
    const session = new api.CompilerSession();
    try {
        const source = examples[1].source;
        for (const [profile, enabled, testMode] of [
            ["debug", true, false],
            ["release", true, false],
            ["debug", true, true],
            ["debug", false, false],
            ["release", true, false],
        ] as const) {
            session.clear_loader_cache();
            session.set_bundled_analysis_enabled(enabled);
            const bytes = session.compile_source_with_vfs_and_profile_test_mode(
                "/main.nepl", source, {}, profile, testMode,
            );
            assert.equal(run(new WebAssembly.Module(bytes), () => ({ errno: 1 })).result, 17);
            const stats = JSON.parse(session.loader_cache_stats_json());
            assert.equal(stats.resource_initialized_bundled_functions > 0,
                expectChecks && enabled && !testMode, `${profile} enabled=${enabled} test=${testMode}`);
        }
    } finally {
        session.free();
    }
});

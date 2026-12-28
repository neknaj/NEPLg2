// コンパイラ基盤の各層は共通 IR を介して接続する。
// 文書中の利用例は複数の層を組み合わせるため、実装の import と include だけを検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { posix }: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compilerSources, rpnSources, mixedSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");

function dependencyOf(file: string, line: string) {
    const found = line.match(/^\s*(?:pub\s+)?#(?:import|include)\s+(?:"([^"]+)"|([^\s"]+))/);
    const path = found?.[1] ?? found?.[2];
    if (!path) return;
    return posix.resolve(path.startsWith(".") ? posix.dirname(file) : "/stdlib",
        path.endsWith(".nepl") ? path : path + ".nepl");
}

function allowed(owner: string, dependency: string) {
    if (owner.startsWith("/stdlib/neplg2/")) {
        if (owner.startsWith("/stdlib/neplg2/core/lower/")) {
            return !dependency.startsWith("/stdlib/compiler/backend/")
                && !dependency.startsWith("/stdlib/neplg2/core/codegen/");
        }
        // コマンドの診断と出力処理は Wasm の公開 API を使い、セクションや命令の実装に直接依存しない。
        return !dependency.startsWith("/stdlib/compiler/backend/wasm/");
    }
    if (/^\/stdlib\/(core|alloc)\//.test(dependency)) return true;
    const layer = owner.split("/")[3];
    const example = owner.startsWith("/examples/compiler/");
    if (dependency.startsWith("/stdlib/compiler/syntax/")) return example || layer === "syntax";
    if (example && dependency.startsWith("/examples/compiler/")) {
        return owner.split("/")[3] === dependency.split("/")[3];
    }
    if (layer === "syntax") return dependency === "/stdlib/compiler/ir/model.nepl";
    if (dependency.startsWith("/stdlib/compiler/ir/")) return true;
    if (layer !== "backend" || !dependency.startsWith("/stdlib/compiler/backend/")) return false;
    const target = (file: string) => file.split("/").slice(4, file.includes("/backend/arm/") ? 6 : 5)
        .join("/").replace(/\.nepl$/, "");
    return target(owner) === "object" || target(dependency) === "common" || target(owner) === target(dependency);
}

test("構文、共通 IR と出力先の実装が入力言語やホストに依存しない", () => {
    const files = { ...compilerSources(), ...rpnSources(), ...mixedSources() };
    const problems: string[] = [];
    const layers = new Set<string>();
    for (const [file, source] of Object.entries(files)) {
        const layer = file.split("/")[3];
        const example = file.startsWith("/examples/compiler/");
        if (!example) {
            layers.add(layer);
            if (!file.startsWith("/stdlib/compiler/" + layer + "/")) problems.push(file);
        }
        for (const [i, line] of source.split("\n").entries()) {
            if (!example && /^\s*\/\/:\|\s*#import\s+"[^"]*examples\//.test(line)) problems.push(file);
            const target = dependencyOf(file, line);
            if (!target) continue;
            const unresolved = /^(?:\/stdlib|\/examples)\/compiler\//.test(target) && !Object.hasOwn(files, target);
            if (!allowed(file, target) || unresolved) problems.push(`${file}:${i+1} → ${target}`);
        }
    }
    assert.deepEqual(layers, new Set(["ir", "backend", "syntax"]));
    assert.deepEqual(problems, []);
});

test("フロントエンドと生成器の間の直接の依存、共通処理から特定の CPU への依存を区別する", () => {
    const ir = "/stdlib/compiler/ir/verify.nepl";
    const front = "/examples/compiler/rpn/frontend.nepl";
    const target = "/stdlib/compiler/backend/x86.nepl";
    const frame = "/stdlib/compiler/backend/common/frame.nepl";
    const prefix = "/stdlib/compiler/syntax/prefix.nepl";
    const mixed = "/examples/compiler/mixed/frontend.nepl";
    assert.ok(allowed(mixed, prefix) && allowed(prefix, "/stdlib/compiler/ir/model.nepl"));
    assert.ok(!allowed(prefix, ir) && !allowed(ir, prefix) && !allowed(target, prefix));
    assert.ok(!allowed(prefix, mixed) && !allowed(prefix, target) && !allowed(mixed, front));
    assert.ok(allowed(front, ir) && allowed(target, ir) && allowed(target, frame));
    assert.ok(!allowed(ir, target) && !allowed(frame, target));
    assert.ok(!allowed(target, "/stdlib/compiler/backend/riscv.nepl"));
    assert.ok(!allowed(target, front) && !allowed(front, target) && !allowed(ir, front));
    assert.ok(!allowed(target, "/stdlib/neplg2/core/pipeline.nepl"));
    assert.ok(!allowed(ir, "/stdlib/std/fs.nepl"));
});

test("NEPL の IR 変換は出力先に依存せず、出力処理は Wasm の公開 API を使う", () => {
    const files = compilerSources("neplg2/core/lower/", "neplg2/core/codegen/wasm/", "neplg2/cli/");
    const problems: string[] = [];
    for (const [file, source] of Object.entries(files)) {
        if (!file.startsWith("/stdlib/neplg2/")) continue;
        for (const [i, line] of source.split("\n").entries()) {
            const target = dependencyOf(file, line);
            if (target && !allowed(file, target)) problems.push(`${file}:${i+1} → ${target}`);
        }
    }
    assert.deepEqual(problems, []);

    const lower = "/stdlib/neplg2/core/lower/ir.nepl";
    const bridge = "/stdlib/neplg2/core/codegen/wasm/binary.nepl";
    const api = "/stdlib/compiler/backend/wasm.nepl";
    assert.equal(dependencyOf(lower, 'pub #import "../codegen/wasm/binary" as wasm'), bridge);
    assert.equal(dependencyOf(lower, '#include "../../../compiler/backend/wasm.nepl"'), api);
    assert.equal(dependencyOf(lower, "#import compiler/backend/wasm as wasm"), api);
    assert.equal(dependencyOf(lower, '//:| #import "compiler/backend/wasm" as wasm'), undefined);
    assert.ok(allowed(lower, "/stdlib/compiler/ir/module.nepl"));
    assert.ok(!allowed(lower, bridge) && !allowed(lower, api));
    assert.ok(allowed(bridge, api) && !allowed(bridge, "/stdlib/compiler/backend/wasm/module.nepl"));
});

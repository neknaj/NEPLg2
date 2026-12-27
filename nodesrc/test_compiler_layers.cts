// コンパイラ基盤の各層は共通 IR を介して接続する。
// 文書中の利用例は複数の層を組み合わせるため、実装の import だけを検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { posix }: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compilerSources, rpnSources, mixedSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");

function allowed(owner: string, dependency: string) {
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
            const path = line.match(/^\s*(?:pub\s+)?#import\s+"([^"]+)"/)?.[1];
            if (!path) continue;
            const target = posix.resolve(path.startsWith(".") ? posix.dirname(file) : "/stdlib",
                path.endsWith(".nepl") ? path : path + ".nepl");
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

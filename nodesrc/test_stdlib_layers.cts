#!/usr/bin/env node
// 条件付き import も対象とし、文書テストの依存は除く。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");

const root = path.join(__dirname, "..", "stdlib");
const cache = new Map<string, string[]>();

function imports(name: string): string[] {
    const known = cache.get(name);
    if (known) return known;
    const source = fs.readFileSync(path.join(root, name + ".nepl"), "utf8");
    const result: string[] = [];
    for (const [, specifier] of source.matchAll(/^[ \t]*(?:pub[ \t]+)?#import[ \t]+"([^"]+)"/gm)) {
        const target = specifier.startsWith(".")
            ? path.posix.join(path.posix.dirname(name), specifier)
            : specifier;
        result.push(target.replace(/\.nepl$/, ""));
    }
    cache.set(name, result);
    return result;
}

// 最短の import 経路を示し、循環があっても各モジュールを一度だけ調べる。
function dependencies(entry: string): Map<string, string> {
    const paths = new Map([[entry, entry]]);
    for (const [name, route] of paths) {
        for (const target of imports(name)) {
            if (!paths.has(target)) paths.set(target, route + " -> " + target);
        }
    }
    return paths;
}

test("core の実装は core だけを import する", () => {
    for (const file of fs.readdirSync(path.join(root, "core"), { recursive: true, encoding: "utf8" })) {
        if (!file.endsWith(".nepl")) continue;
        const name = "core/" + file.replaceAll(path.sep, "/").slice(0, -5);
        for (const target of imports(name)) {
            assert.ok(target.startsWith("core/"), `${name} -> ${target}`);
        }
    }
});

for (const entry of [
    "core/math/i32/decimal", "core/str", "core/traits/eq",
    "core/hash/fnv1a32", "core/hash/hash32", "core/traits/hash", "core/traits/hash_key",
    "core/str/number", "core/str/integer/parse", "core/str/float/parse",
    "core/traits/debug", "core/traits/deserialize", "core/traits/serialize", "core/traits/stringify",
]) {
    test(`${entry} は領域の確保とホストの入出力に依存しない`, () => {
        for (const [name, route] of dependencies(entry)) {
            assert.ok(name.startsWith("core/"), route);
            assert.notEqual(name, "core/mem/allocator", route);
        }
    });
}

test("等値比較は数値変換、ビット演算、128 ビット整数、浮動小数点演算を読み込まない", () => {
    for (const [, route] of dependencies("core/traits/eq")) {
        assert.doesNotMatch(route, /core\/math\/(?:convert|int128|i32\/bitwise|f(?:32|64)\/(?:binary|unary))\b/, route);
    }
});

test("診断文の生成は core と alloc で完結する", () => {
    for (const [name, route] of dependencies("alloc/diag/diag")) {
        assert.match(name, /^(?:core|alloc)\//, route);
    }
});

test("Vec の実装から再公開元へ戻る import 経路がない", () => {
    const entry = "alloc/collections/vec";
    for (const [name, route] of dependencies(entry)) {
        assert.ok(!imports(name).includes(entry), route + " -> " + entry);
    }
});

test("標準出力は文字列の構築や環境固有の処理を直接呼び出さない", () => {
    const entry = "std/stdio/print";
    for (const name of imports(entry)) {
        assert.match(name, /^(?:core|std)\//, entry + " -> " + name);
    }
    for (const [name, route] of dependencies(entry)) {
        assert.doesNotMatch(name, /^alloc\/string\/(?:integer\/format|builder)(?:\/|$)/, route);
    }
});

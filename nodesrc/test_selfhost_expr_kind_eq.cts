#!/usr/bin/env node
// 各列挙型の宣言から引数を生成し、バリアントとその値が一致する組だけを等しいと判定する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

const root = path.resolve(__dirname, "..", "stdlib");
const modules = [
    ["call_candidate", "SelfhostGenericInferenceState"],
    ["expectation", "SelfhostTypeExpectationSource"],
    ["model", "SelfhostCallReduceErrorKind"],
];

function declaration(file: string, name: string) {
    const modulePath = "neplg2/core/check/expr/" + file;
    const lines = fs.readFileSync(path.join(root, modulePath + ".nepl"), "utf8").split(/\r?\n/);
    const header = lines.indexOf("pub enum " + name + ":");
    assert.notEqual(header, -1, name);
    const variants: string[] = [];
    for (const line of lines.slice(header + 1)) {
        if (line.trim() === "" || /^\s+\/\//.test(line)) continue;
        if (!/^\s/.test(line)) break;
        if (name === "SelfhostGenericInferenceState" && line === "    Constrained %TypeBounds") {
            // 制約の開始位置、終了位置、推論変数の番号を一つずつ変えて独立に照合する。
            for (const bounds of ["2 6 0", "1 6 0", "2 7 0", "2 6 1"]) {
                variants.push("Constrained TypeBounds " + bounds);
            }
            continue;
        }
        assert.match(line, /^    \w+$/, "値を伴うバリアントには比較用の引数が必要である");
        variants.push(line.trim());
    }
    assert.ok(variants.length > 1, name);
    return { modulePath, name, variants };
}

test("推論状態と型制約、期待型の由来、呼び出しエラーの全バリアントで Eq が一致を判定する", () => {
    const groups = modules.map(([file, name]) => declaration(file, name));
    const source = [
        "#entry main",
        "#target core",
        "#indent 4",
        '#import "core/traits/eq" as *',
        '#import "neplg2/core/check/expr/trait_bounds" as { TypeBounds }',
        ...groups.map(({ modulePath }) => '#import "' + modulePath + '" as *'),
    ];
    for (const { name, variants } of groups) {
        source.push("fn select_" + name + " %fn i32 " + name + " \\index:", "    match index:");
        variants.forEach((variant, i) => {
            const index = i === variants.length - 1 ? "_" : String(i);
            source.push("        " + index + ": " + name + "::" + variant);
        });
    }
    source.push("fn main %fn i32 fn i32 fn i32 bool \\group\\a\\b:", "    match group:");
    groups.forEach(({ name }, i) => {
        const select = "select_" + name;
        source.push("        " + i + ": eq " + select + " a " + select + " b");
    });
    source.push("        _: false", "");
    const module = compile(source.join("\n"), loadStdlibVfsFromFs(root));
    const { main } = new WebAssembly.Instance(module).exports;
    assert.equal(typeof main, "function");
    const equal = main as (group: number, left: number, right: number) => number;
    for (const [group, { name, variants }] of groups.entries()) {
        for (const [a, left] of variants.entries()) {
            for (const [b, right] of variants.entries()) {
                assert.equal(equal(group, a, b), Number(a === b), name + " " + left + " / " + right);
            }
        }
    }
});

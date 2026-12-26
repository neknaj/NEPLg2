#!/usr/bin/env node
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

test("引数個数が違う同名関数には定義元と import 先で同じ規則を適用する", () => {
    const short = String.raw`pub fn select %fn bool fn i32 i32 \ok\n: if ok n 0`;
    const long = String.raw`pub fn select %fn i32 fn i32 fn i32 fn i32 i32 \a\b\c\d: d`;
    const overlapping = String.raw`pub fn select %fn i32 fn i32 i32 \a\b: b`;
    function moduleFor(declarations: string, separate: boolean, expression: string) {
        const source = String.raw`#entry main
#target core
#no_prelude
${separate ? '#import "./choices" as *' : declarations}
fn step %fn i32 fn i32 i32 \a\b: a
fn main %fn void i32 \void:
    ${expression}
`;
        const files: Record<string, string> = separate ? { "/virtual/choices.nepl": declarations } : {};
        return compile(source, files);
    }
    for (const separate of [false, true]) {
        for (const declarations of [[short, long], [long, short]]) {
            const module = moduleFor(declarations.join("\n") + "\n", separate, "1 |> select 2 step 3 4 5");
            assert.equal((new WebAssembly.Instance(module).exports.main as () => number)(), 5);
        }
        assert.throws(() => moduleFor(overlapping + "\n" + long + "\n", separate, "0"), error => {
            const codes = String(error).match(/error\[[^\]]+\]/g);
            assert.ok(codes && codes.includes("error[type.overload.ambiguous]"), String(error));
            assert.ok(!codes.includes("error[type.argument.arity_mismatch]"), String(error));
            return true;
        });
    }
});

test("文字リテラルを受け取れる候補についても前置式の境界を検査する", () => {
    const short = String.raw`pub fn select %fn char i32 \c: 1`;
    const long = String.raw`pub fn select %fn i32 fn i32 i32 \c\v: v`;
    const integer = String.raw`pub fn select %fn i32 i32 \c: 2`;
    for (const expression of ["outer select 'x' 3", "'x' |> select 3"]) {
        const source = String.raw`#entry main
#target core
#no_prelude
#import "./choices" as *
fn outer %fn i32 fn i32 i32 \a\b: b
fn main %fn void i32 \void:
    ${expression}
`;
        for (const declarations of [[short, long], [long, short]]) {
            assert.throws(() => compile(source, { "/virtual/choices.nepl": declarations.join("\n") + "\n" }),
                /error\[type\.overload\.ambiguous\]/);
        }
    }
    for (const [type, expected] of [["char", 1], ["i32", 2]] as const) {
        const module = compile(String.raw`#entry main
#target core
#no_prelude
${short}
${integer}
fn main %fn void i32 \void:
    select %${type} 'x'
`);
        assert.equal((new WebAssembly.Instance(module).exports.main as () => number)(), expected);
    }
});

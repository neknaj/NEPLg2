#!/usr/bin/env node
// 比較関数には元の位置を渡す。順序が等しい要素も区別し、要素の消失と安定性を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

const stable = new Set(["sort_insertion", "sort_gnome", "sort_bubble", "sort_cocktail", "sort_merge"]);
for (const algorithm of [
    ...stable, "sort_selection", "sort_shell", "sort_comb", "sort_quick", "sort_heap", "sort",
]) {
    test(`${algorithm} は長さ 0〜6 の全 1,093 列で要素の重複数を維持して昇順に整列する`, () => {
        const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/field" as *
#import "core/traits/copy" as *
#import "core/traits/ord" as *
#extern "probe" "less" fn compare_tags %fn i32 fn i32 bool

struct Item:
    tag %i32
impl Clone for Item:
    fn clone %fn &Item Item \x: *x
impl Copy for Item:
    fn copy_mark %fn Item Item \x: x
impl Ord for Item:
    fn lt %fn Item fn Item bool \a\b:
        compare_tags (get a "tag") (get b "tag")
    fn le %fn Item fn Item bool \a\b:
        not compare_tags (get b "tag") (get a "tag")

fn main %impure fn i32 i32 \n:
    let mut v %Vec Item unwrap_ok new
    let mut i 0
    while lt i n:
        do:
            set v unwrap_ok push v (Item (add i 1))
            set i add i 1
    unwrap_ok ${algorithm} &v
    let mut out 1
    set i 0
    while lt i len &v:
        do:
            let item unwrap get &v i
            set out add (mul out 8) (get item "tag")
            set i add i 1
    free v
    out
`);
        let keys: number[] = [];
        let comparisons = 0;
        const { main } = new WebAssembly.Instance(module, {
            probe: {
                less(a: number, b: number) {
                    // タグは 1 から n までである。範囲外の値を比較に渡すと、整列結果に
                    // 影響しない場合もここで検出する。
                    assert.ok(1 <= a && a <= keys.length && 1 <= b && b <= keys.length,
                        `invalid tags ${a}, ${b} for [${keys}]`);
                    ++comparisons;
                    return Number(keys[a - 1] < keys[b - 1]);
                },
            },
        }).exports;
        const sort = main as (length: number) => number;
        for (let n = 0; n <= 6; ++n) {
            const tags = Array.from({ length: n }, (_, i) => i + 1);
            for (let code = 0; code < 3 ** n; ++code) {
                keys = tags.map(tag => Math.floor(code / 3 ** (tag - 1)) % 3 - 1);
                comparisons = 0;
                // 先頭の 1 は番兵であり、整列後の長さが変われば検出できる。
                const encoded = sort(n).toString(8);
                assert.equal(encoded[0], "1");
                const output = Array.from(encoded.slice(1), Number);
                const expected = [...tags].sort((a, b) => keys[a - 1] - keys[b - 1]);
                assert.deepEqual([...output].sort((a, b) => a - b), tags, `input [${keys}]`);
                assert.deepEqual(output.map(t => keys[t - 1]), expected.map(t => keys[t - 1]), `input [${keys}]`);
                if (stable.has(algorithm)) assert.deepEqual(output, expected, `unstable order for [${keys}]`);
                if (n < 2) assert.equal(comparisons, 0);
                if (n === 2 && ["sort_insertion", "sort_shell", "sort_gnome"].includes(algorithm)) {
                    assert.equal(comparisons, 1, `unexpected comparison for [${keys}]`);
                }
            }
        }
        if (algorithm === "sort_quick" || algorithm === "sort") {
            // 同順位の要素を再分割すると比較回数が二次的に増加する。
            for (const order of [0, 1, -1]) {
                keys = Array.from({ length: 1024 }, (_, i) => order * Math.floor(i / 4));
                comparisons = 0;
                sort(keys.length);
                assert.ok(comparisons <= keys.length, `monotone sequence required ${comparisons} comparisons`);
            }
            keys = Array.from({ length: 1024 }, (_, i) => i % 3);
            comparisons = 0;
            sort(keys.length);
            assert.ok(comparisons <= 7 * keys.length, `repeated keys required ${comparisons} comparisons`);
        }
    });
}

test("quick sort は昇順、降順、全要素が等しい入力で呼び出しスタックを使い切らない", () => {
    const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "alloc/collections/vec/sort" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
fn main %impure fn i32 impure fn i32 i32 \order\n:
    let mut v %Vec i32 unwrap_ok new
    let mut i 0
    while lt i n:
        do:
            let x if eq order 0 7 (if gt order 0 i (sub (sub n 1) i))
            set v unwrap_ok push v x
            set i add i 1
    unwrap_ok sort &v
    let mut matches 0
    set i 0
    while lt i len &v:
        do:
            let expected if eq order 0 7 i
            let actual unwrap get &v i
            set matches add matches (if eq expected actual 1 0)
            set i add i 1
    let valid eq n len &v
    free v
    if valid matches -1
`);
    const { main } = new WebAssembly.Instance(module).exports;
    for (const order of [1, -1, 0]) {
        assert.equal((main as (order: number, n: number) => number)(order, 16384), 16384);
    }
});

test("comb sort の間隔は i32 の上限まで厳密な整数商に一致する", () => {
    // 非公開の添字計算を、巨大な配列の確保から独立に検査する。
    const source = fs.readFileSync(path.join(__dirname, "../stdlib/alloc/collections/vec/sort/simple/gap.nepl"), "utf8");
    const module = compile(String.raw`#entry main
#target core
#no_prelude
${source}

fn main %fn i32 i32 \gap: next_gap gap
`);
    const next = new WebAssembly.Instance(module).exports.main as (gap: number) => number;
    for (const base of [1, 214748350, 2147483647 - 39]) {
        for (let n = base; n < base + 40; ++n) {
            assert.equal(next(n), Math.max(1, Number((10n * BigInt(n)) / 13n)));
        }
    }
});

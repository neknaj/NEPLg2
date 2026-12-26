// ホストや利用者のヒープに領域が流出しない計算で、反復をまたぐ値と線形メモリを検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

const pair = String.raw`#target core
#entry main
#indent 4
#no_prelude
#import "core/math/i32" as *
#import "core/traits/copy" as *

struct Pair:
    a %i32
    b %i32

impl Clone for Pair:
    fn clone %fn &Pair Pair \value: *value

impl Copy for Pair:
    fn copy_mark %fn Pair Pair \value: value

fn step %fn Pair Pair \p:
    Pair p.b (add p.a 1)
`;

function instantiate(source: string) {
    const module = compile(pair + source);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const { memory, main } = new WebAssembly.Instance(module).exports;
    assert.ok(memory instanceof WebAssembly.Memory && typeof main === "function");
    return { memory, main, end: () => new DataView(memory.buffer).getUint32(0, true) };
}

function check(source: string, evaluate: (n: number) => number) {
    const { memory, main, end } = instantiate(source);
    const base = end();
    const bytes = memory.buffer.byteLength;
    for (const n of [0, 1, 2, 3, 8192, 8193, 8192, 0]) {
        assert.equal(main(n), evaluate(n), `反復回数 ${n}`);
        assert.equal(end(), base);
        assert.equal(memory.buffer.byteLength, bytes);
    }
}

test("構造体を更新するループの一時領域を再利用し、外側の値を保持する", () => {
    check(String.raw`
fn main %fn i32 i32 \n:
    let mut p Pair 1 3
    let original p
    let mut i 0
    while lt i n:
        do:
            set p step p
            set i add i 1
    add (sub original.a 1) (add p.a p.b)
`, (n) => n + 4);
});

test("反復をまたぐ二つの構造体を同時に入れ替える", () => {
    check(String.raw`
fn main %fn i32 i32 \n:
    let mut a Pair 10 11
    let mut b Pair 20 21
    let mut i 0
    while lt i n:
        do:
            let saved a
            set a b
            set b saved
            set i add i 1
    sub a.a b.b
`, (n) => n % 2 === 0 ? -11 : 9);
});

test("入れ子のループから外側の変数を更新する", () => {
    check(String.raw`
fn main %fn i32 i32 \n:
    let mut p Pair 1 3
    let mut i 0
    while lt i n:
        do:
            let mut j 0
            while lt j 3:
                do:
                    set p step p
                    set j add j 1
            set i add i 1
    add p.a p.b
`, (n) => 4 + n * 3);
});

test("間接呼び出しで生成した入れ子の値から要素を取り出す", () => {
    check(String.raw`
struct Cell:
    p %Pair
    n %i32

fn change %fn Pair fn fn Pair Pair Cell \p\f:
    Cell (f p) p.a

fn main %fn i32 i32 \n:
    let mut p Pair 1 3
    let mut i 0
    while lt i n:
        do:
            let cell change p @step
            set p cell.p
            set i add i 1
    add p.a p.b
`, (n) => n + 4);
});

test("ループ内に閉じた構造体を整数へ射影する", () => {
    check(String.raw`
fn main %fn i32 i32 \n:
    let mut i 0
    while lt i n:
        do:
            let p Pair (add i 1) 0
            set i p.a
    i
`, (n) => n);
});

test("構造体を返すエントリは先行する結果の領域を保持する", () => {
    const { main, memory } = instantiate(String.raw`
fn main %fn i32 Pair \n:
    Pair n (add n 1)
`);
    const a = main(4);
    const b = main(9);
    const values = new DataView(memory.buffer);
    assert.deepEqual([a, b].map(p => [values.getInt32(p, true), values.getInt32(p + 4, true)]), [[4, 5], [9, 10]]);
});

test("生の Wasm が線形メモリを読む場合は確保領域を維持する", () => {
    const { main, end } = instantiate(String.raw`
fn read %impure fn i32 i32 \p:
    #wasm:
        local.get $p
        i32.load

fn main %impure fn i32 i32 \n:
    let p Pair n (add n 1)
    add (read 0) p.a
`);
    const base = end();
    assert.equal(main(3), base + 8 + 3);
    assert.equal(end(), base + 8);
});

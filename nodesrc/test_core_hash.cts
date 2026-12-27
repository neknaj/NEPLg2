#!/usr/bin/env node
// コレクションのハッシュ値を、UTF-8 の各バイトを順に処理する参照実装と照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

function fnv1a32(bytes: Uint8Array): number {
    let state = 0x811c9dc5 | 0;
    for (const byte of bytes) state = Math.imul(state ^ byte, 16777619);
    return state;
}

function mix(hash: number): number {
    hash = Math.imul(hash ^ (hash >>> 16), 0x85ebca6b);
    hash = Math.imul(hash ^ (hash >>> 13), 0xc2b2ae35);
    return hash ^ (hash >>> 16);
}

function verify(text: string, splits: number[]) {
    const bytes = Buffer.from(text);
    const raw = fnv1a32(bytes);
    const expected = mix(raw);
    const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "core/math/i32" as *
#import "core/hash/fnv1a32" as fnv
#import "core/hash/hash32" as primitive
#import "core/traits/hash" as *
#import "core/traits/hash_key" as *
#import "core/traits/copy/primitive" as *
fn main %fn i32 i32 \split:
    let text "${text.replaceAll("\0", "\\x00")}"
    if eq split -1:
        then: primitive::hash32 text
        else:
            if eq split -2:
                then: hash32 text
                else:
                    if eq split -3:
                        then: HashKey::hash32 text
                        else:
                            if eq split -4:
                                then: hash_with DefaultHash32 text
                                else:
                                    fnv::new
                                    |> fnv::update text 0 split
                                    |> fnv::update text split ${bytes.length}
                                    |> fnv::finalize
`);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const { main } = new WebAssembly.Instance(module, {}).exports;
    const run = main as (split: number) => number;
    const methods = [[-1, "primitive::hash32"], [-2, "hash32"], [-3, "HashKey::hash32"], [-4, "hash_with"]] as const;
    for (const [method, name] of methods) assert.equal(run(method), expected, name);
    for (const split of splits) assert.equal(run(split), raw, `split ${split}`);
}

test("NUL と UTF-8 の継続バイトを含む文字列をすべてのバイト位置で分割する", () => {
    const text = "a\0あ𠮷e\u0301";
    verify(text, Array.from({ length: Buffer.byteLength(text) + 1 }, (_, index) => index));
});

test("49,999 バイトのキーをホスト関数なしで処理し、各経路の値を照合する", () => {
    const text = "あ".repeat(16_666) + "a";
    assert.equal(Buffer.byteLength(text), 49_999);
    verify(text, [0, 1, 2, 25_000, 49_998, 49_999]);
});

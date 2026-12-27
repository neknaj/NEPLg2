#!/usr/bin/env node
// 符号列を独立に計算し、長さと全バイトを照合する。確保失敗時は既存の内容と領域を検査する。
const path: typeof import("node:path") = require("node:path");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const source = String.raw`#entry main
#target core
#no_prelude
#import "alloc/io/leb128" as leb
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/cast" as *
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *

#extern "sample" "unsigned" fn unsigned %fn void bool
#extern "sample" "byte" fn send %impure fn i32 unit

fn collect %impure fn ByteBuilder unit \builder:
    let bytes unwrap_ok byte_builder_finish builder
    let count io_bytebuf_len &bytes
    let mut index 0
    while lt index count:
        do:
            send unwrap io_bytebuf_byte_at &bytes index
            set index add index 1
    io_bytebuf_free bytes

fn main %impure fn i32 i32 \value:
    let start unwrap_ok byte_builder_with_capacity 2
    let prefix unwrap_ok byte_builder_push_u8 start 42
    let pattern %u32 cast value
    let expected if unsigned (leb::len pattern) (leb::len value)
    let result if unsigned (leb::append prefix pattern) (leb::append prefix value)
    match result:
        Result::Ok builder:
            collect builder
            expected
        Result::Err error:
            let kind byte_builder_error_kind &error
            collect byte_builder_error_builder error
            match kind:
                StdErrorKind::OutOfMemory: -1
                _: -2
`;

// 標準ライブラリの先頭ゼロ数による長さ計算とは独立に、残りの値と符号ビットから停止位置を求める。
function reference(value: number, unsigned: boolean): number[] {
    const bytes: number[] = [];
    let rest = unsigned ? value >>> 0 : value | 0;
    for (;;) {
        const low = rest & 127;
        rest = unsigned ? rest >>> 7 : rest >> 7;
        const negative = (low & 64) !== 0;
        if (unsigned ? rest === 0 : negative ? rest === -1 : rest === 0) {
            return [...bytes, low];
        }
        bytes.push(low | 128);
    }
}

test("整数の全ビット位置と符号拡張を LEB128 の出力と照合する", () => {
    const root = path.resolve(__dirname, "..", "stdlib");
    const module = compile(source, { ...loadStdlibVfsFromFs(root), ...allocatorFiles() });
    const words = new Set([0, -1, 624485, -624485, 0x55555555, 0xaaaaaaaa | 0]);
    for (let bit = 0; bit < 32; bit++) {
        for (const sign of [-1, 1]) {
            for (const delta of [-1, 0, 1]) {
                words.add((sign * 2 ** bit + delta) | 0);
            }
        }
    }
    for (const unsigned of [false, true]) {
        for (const word of words) {
            const expected = reference(word, unsigned);
            const bytes: number[] = [];
            const sample = {
                unsigned: () => Number(unsigned),
                byte: (value: number) => { bytes.push(value); },
            };
            const name = unsigned ? `u32 ${word >>> 0}` : `i32 ${word}`;
            const complete = observe(module, word, 0, { sample });
            assert.equal(complete.result, expected.length, name);
            assert.deepEqual(bytes, [42, ...expected], name);
            assert.equal(complete.live.size, 0, name);
            // 先頭 1 バイトは使用済みで、残り 1 バイトは空いている。複数バイトを追加するときだけ拡張する。
            if (expected.length === 1) {
                assert.equal(complete.requests.length, 1, name);
            } else {
                bytes.length = 0;
                const failed = observe(module, word, 2, { sample });
                assert.equal(failed.result, -1, name);
                assert.deepEqual(bytes, [42], name);
                assert.equal(failed.live.size, 0, name);
            }
        }
    }
});

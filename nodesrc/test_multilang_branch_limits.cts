#!/usr/bin/env node
// Clang のアセンブラで照合した境界値を検査する。
// 巨大な関数を確保せず、仮想ファイルシステム上で各生成器の内部関数を呼ぶ。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const sources = compilerSources("alloc/io/endian/little");
const base = "/stdlib/compiler/backend/";

for (const target of ["thumb", "aarch64"]) {
    sources[base + "arm/" + target + "/generate.nepl"] += String.raw`
pub fn probe %fn i32 Output \delta:
    jump output::reserve 4 delta
`;
}
sources[base + "riscv/generate.nepl"] += String.raw`
pub fn probe %fn RiscvTarget fn i32 Output \target\delta:
    jump output::reserve 8 target delta
`;

const branch = String.raw`#entry main
#target core
#no_prelude
#import "compiler/backend/arm/aarch64/generate" as a64
#import "compiler/backend/arm/thumb/generate" as thumb
#import "compiler/backend/riscv/generate" as rv
#import "compiler/backend/riscv/types" as { RiscvTarget }
#import "compiler/backend/common/output" as { OutputError, finish }
#import "alloc/io/bytebuf" as *
#import "alloc/io/endian/little" as little
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *

fn main %fn i32 fn i32 fn i32 i32 \mode\delta\offset:
    let code match mode:
        0: a64::probe delta
        1: thumb::probe delta
        2: rv::probe RiscvTarget::RV32I delta
        _: rv::probe RiscvTarget::RV64I delta
    let width if lt mode 2 4 8
    match finish code width:
        Result::Ok bytes:
            let value unwrap little::read &bytes offset
            free bytes
            value
        Result::Err reason:
            match reason:
                OutputError::TooLarge: 0
                _: -1
`;

test("分岐変位の上限、命令境界、RISC-V の下位 12 ビットの符号を検査する", () => {
    const instance = new WebAssembly.Instance(compile(branch, sources));
    const probe = instance.exports.main as (mode: number, delta: number, offset: number) => number;
    function check(mode: number, delta: number, word: number, offset = 0) {
        assert.equal(probe(mode, delta, offset) >>> 0, word, `mode=${mode}, delta=${delta}, offset=${offset}`);
    }

    // AArch64 の分岐元は B 自体のアドレスである。
    check(0, 0, 0x14000001);
    check(0, 20, 0x14000006);
    check(0, 0x07fffff8, 0x15ffffff);
    for (const delta of [-4, 2, 0x07fffffc, 0x7fffffff]) check(0, delta, 0);

    // Thumb の B.W は命令末尾からの半語単位の変位を符号化する。
    check(1, 0, 0xb800f000);
    check(1, 10, 0xb805f000);
    check(1, 0x3ffffe, 0xbffff3ff);
    check(1, 0x400000, 0xb000f000);
    check(1, 0x800000, 0x9800f000);
    check(1, 0xfffffe, 0x97fff3ff);
    for (const delta of [-2, 1, 0x1000000]) check(1, delta, 0);

    // AUIPC と JALR の連結時、下位 12 ビットが負なら上位 20 ビットに 1 を加える。
    for (const mode of [2, 3]) {
        for (const [delta, upper, lower] of [
            [0, 0x317, 0x00830067],
            [2036, 0x317, 0x7fc30067],
            [2040, 0x1317, 0x80030067],
            [4084, 0x1317, 0xffc30067],
            [4088, 0x1317, 0x00030067],
            [0x7ffff7f4, 0x7ffff317, 0x7fc30067],
        ]) {
            check(mode, delta, upper);
            check(mode, delta, lower, 4);
        }
        for (const delta of [-4, 2, 0x7ffffff8]) check(mode, delta, 0);
    }
    check(2, 0x7ffffff4, 0x80000317);
    check(2, 0x7ffffff4, 0xffc30067, 4);
    check(3, 0x7ffff7f8, 0);
});

sources[base + "common/branches.nepl"] += String.raw`
pub fn probe %fn i32 fn i32 fn i32 fn i32 i32 \start\end\index\target:
    let out reserve 8 |> word start |> word end
    let bytes unwrap_ok finish out 8
    let result distance &bytes index target
    free bytes
    match result:
        Option::None: -1
        Option::Some value: value
`;

test("位置表の添字を 4 倍する前に検査し、後方の分岐先と不正な位置を拒否する", () => {
    const instance = new WebAssembly.Instance(compile(String.raw`#entry main
#target core
#no_prelude
#import "compiler/backend/common/branches" as b
fn main %fn i32 fn i32 fn i32 fn i32 i32 \start\end\index\target:
    b::probe start end index target
`, sources));
    const probe = instance.exports.main as (start: number, end: number, index: number, target: number) => number;
    assert.equal(probe(20, 28, 0, 1), 8);
    assert.equal(probe(20, 20, 0, 1), 0);
    assert.equal(probe(0, 0x7fffffff, 0, 1), 0x7fffffff);
    assert.equal(probe(-1, 28, 0, 1), -1);
    assert.equal(probe(28, 20, 0, 1), -1);
    for (const [index, target] of [[-1, 1], [0, 0], [1, 0], [0, 2], [0, 0x40000001], [0x40000000, 0x40000001]]) {
        assert.equal(probe(20, 28, index, target), -1);
    }
});

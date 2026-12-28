#!/usr/bin/env node
// NDF/1 の Bytes として受け渡す全バイトを、標準ライブラリから独立した符号列と照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

const modes = { inspect: 0, encode: 1, decode: 2 };
const errors = {
    UnexpectedEnd: 1, InvalidType: 2, InvalidLength: 3, InvalidTag: 4,
    NonCanonical: 5, TrailingData: 6, TooLarge: 7,
};
const outOfMemory = 8;
const cases = Object.entries(errors).map(([name, status]) =>
    `        NdfBytesError::${name} at:\n            emit 2 at\n            ${status}`);

const source = String.raw`#entry main
#target core
#no_prelude
#import "alloc/encoding/ndf/bytes" as ndf
#import "alloc/encoding/ndf/bytes" as { NdfBytesError }
#import "alloc/io/bytebuf" as *
#import "alloc/io/bytebuilder" as *
#import "core/math/i32" as *
#import "core/result" as *
#extern "sample" "mode" fn mode %fn void i32
#extern "sample" "read" fn read %impure fn i32 i32
#extern "sample" "emit" fn emit %impure fn i32 impure fn i32 unit

fn report %impure fn NdfBytesError i32 \error:
    match error:
${cases.join("\n")}
        NdfBytesError::Storage reason:
            match reason:
                StdErrorKind::OutOfMemory: ${outOfMemory}
                _: -1

fn collect %impure fn i32 impure fn &ByteBuf unit \stream\data:
    let mut i 0
    while lt i len data:
        do:
            emit stream byte_at_or data i -1
            set i add i 1

fn inspect %impure fn &ByteBuf i32 \data:
    match ndf::inspect data:
        Result::Err error: report error
        Result::Ok range:
            emit 2 range.start
            emit 2 range.end
            0

fn transmit %impure fn Result ByteBuf NdfBytesError i32 \result:
    match result:
        Result::Err error: report error
        Result::Ok output:
            collect 0 &output
            free output
            0

fn main %impure fn i32 i32 \size:
    let mut builder unwrap_ok byte_builder_with_capacity size
    let mut i 0
    while lt i size:
        do:
            set builder unwrap_ok push builder read i
            set i add i 1
    let data unwrap_ok finish builder
    let status match mode:
        ${modes.inspect}: inspect &data
        ${modes.encode}: transmit ndf::encode &data
        ${modes.decode}: transmit ndf::decode &data
        _: -2
    collect 1 &data
    free data
    status
`;

let compiled: WebAssembly.Module | undefined;

// 先に入力用の領域を確保し、検査と変換の後で入力を読み直す。
// 集成型を表現するために処理系が確保した領域は、ライブラリの確保要求に含めない。
function exercise(mode: keyof typeof modes, input: Buffer, outputSize = 0, failOutput = false) {
    if (!compiled) {
        const root = path.resolve(__dirname, "..", "stdlib");
        const files = loadStdlibVfsFromFs(root);
        compiled = compile(source, { ...files, ...allocatorFiles(files) });
    }
    const label = `${mode} 長さ ${input.length} 先頭 ${input.subarray(0, 12).toString("hex")} 確保失敗 ${failOutput}`;
    const streams: number[][] = [[], [], []];
    const expectedRequests = [input.length, outputSize].filter(size => size > 0);
    if (failOutput) assert.ok(outputSize > 0);
    const failAt = failOutput ? expectedRequests.length : 0;
    const run = observe(compiled, input.length, failAt, {
        sample: {
            mode() { return modes[mode]; },
            read(i: number) {
                assert.ok(i >= 0 && i < input.length, label);
                return input[i];
            },
            emit(stream: number, value: number) {
                if (stream !== 2) assert.ok(value >= 0 && value <= 255, label);
                streams[stream].push(value);
            },
        },
    });
    assert.deepEqual(Buffer.from(streams[1]), input, label);
    assert.deepEqual(run.requests, expectedRequests, label);
    assert.equal(run.live.size, 0, label);
    assert.equal(run.frees, expectedRequests.length - Number(failOutput), label);
    return { status: run.result, bytes: Buffer.from(streams[0]), positions: streams[2] };
}

function hex(text: string) {
    const digits = text.replaceAll(" ", "");
    const bytes = Buffer.from(digits, "hex");
    assert.equal(bytes.toString("hex"), digits);
    return bytes;
}

function roundTrip(input: Buffer, header: string) {
    const prefix = hex(header);
    const wire = Buffer.concat([prefix, input]);
    const encoded = exercise("encode", input, wire.length);
    assert.deepEqual(encoded, { status: 0, bytes: wire, positions: [] });
    assert.deepEqual(exercise("inspect", encoded.bytes), {
        status: 0, bytes: Buffer.alloc(0), positions: [prefix.length, wire.length],
    });
    const decoded = exercise("decode", encoded.bytes, input.length);
    assert.deepEqual(decoded, { status: 0, bytes: input, positions: [] });
    assert.deepEqual(exercise("encode", decoded.bytes, wire.length), encoded);
}

test("NDF/1 Bytes の長さを最短の表現で記録し、任意のバイト列を保持する", () => {
    roundTrip(hex("00 ff 80"), "82 06 43");
    for (const [n, header] of [
        [0, "40"], [1, "41"], [23, "57"], [24, "58 18"], [255, "58 ff"],
        [256, "59 01 00"], [258, "59 01 02"], [65535, "59 ff ff"], [65536, "5a 00 01 00 00"],
    ] as const) {
        const data = Buffer.alloc(n);
        for (let i = 0; i < n; ++i) data[i] = i & 255;
        roundTrip(data, "82 06 " + header);
    }
});

function nirExample() {
    const fixtures: { format: string; version: number; cases: { name: string; hex: string }[] } =
        require("../tests/compiler/ir_prefix_fixtures.json");
    assert.equal(fixtures.format, "NIR");
    assert.equal(fixtures.version, 4);
    const sample = fixtures.cases.find(item => item.name === "spacing");
    assert.ok(sample);
    const bytes = hex(sample.hex);
    assert.equal(bytes.length, 76);
    assert.deepEqual(bytes.subarray(0, 4), hex("4e 49 52 04"));
    return bytes;
}

test("NIR 第 4 版の 76 バイトをそのまま転送し、内容の解釈を呼び出し側に委ねる", () => {
    const payload = nirExample();
    roundTrip(payload, "82 06 58 4c");
    // 先頭の識別子だけでも Bytes の内容としては有効である。
    roundTrip(payload.subarray(0, 4), "82 06 44");
});

function reject(input: Buffer, reason: keyof typeof errors, at: number) {
    for (const mode of ["inspect", "decode"] as const) {
        const actual = exercise(mode, input);
        assert.deepEqual(actual, { status: errors[reason], bytes: Buffer.alloc(0), positions: [at] },
            mode + " " + input.toString("hex"));
    }
}

test("NDF/1 の全 12 種類の符号列を Bytes の内容として保存し、復号は一段で止める", () => {
    // スキーマ参照はパッケージ p、版 1、32 バイトの検査用ダイジェストである。
    // Bytes の処理は Record と Variant の型名やフィールドを解釈しない。
    const schema = "83 61 70 01 58 20 " + "00 ".repeat(32);
    const vectors = [
        ["81 00", "42"],                                 // Unit
        ["82 01 f5", "43"],                              // Bool
        ["82 02 18 18", "44"],                           // U64
        ["83 03 f5 42 01 00", "46"],                     // Integer
        ["83 04 83 03 f4 41 01 42 01 02", "4a"],         // Rational
        ["82 05 60", "43"],                              // Text
        ["82 06 40", "43"],                              // Bytes
        ["82 07 82 81 00 81 08", "47"],                  // List
        ["81 08", "42"],                                 // None
        ["82 09 82 06 40", "45"],                        // Some
        ["84 0a " + schema + "61 52 81 82 06 40", "58 2e"], // Record
        ["85 0b " + schema + "61 54 61 56 80", "58 2d"],    // Variant
    ] as const;
    assert.equal(vectors.length, 12);
    for (const [tag, [value, length]] of vectors.entries()) {
        const wire = hex(value);
        assert.equal(wire[1], tag);
        roundTrip(wire, "82 06 " + length);
        if (wire[0] !== 0x82) reject(wire, "InvalidLength", 0);
        else if (tag !== 6) reject(wire, "InvalidTag", 1);
        else assert.deepEqual(exercise("decode", wire), { status: 0, bytes: Buffer.alloc(0), positions: [] });
    }
});

test("形式、最短性、容量に違反する入力を出力領域の確保前に拒否する", () => {
    for (const [bytes, reason, at] of [
        ["9f 06 40 ff", "InvalidType", 0],
        ["81 06", "InvalidLength", 0],
        ["83 06 40 40", "InvalidLength", 0],
        ["98 02 06 40", "NonCanonical", 0],
        ["82 18 06 40", "NonCanonical", 1],
        ["82 c6 40", "InvalidType", 1],
        ["82 06 60", "InvalidType", 2],
        ["82 06 5c", "InvalidType", 2],
        ["82 06 5f 40 ff", "InvalidType", 2],
        ["82 06 58 00", "NonCanonical", 2],
        ["82 06 58 17", "NonCanonical", 2],
        ["82 06 59 00 ff", "NonCanonical", 2],
        ["82 06 5a 00 00 ff ff", "NonCanonical", 2],
        ["82 06 5b 00 00 00 00 ff ff ff ff", "NonCanonical", 2],
        ["82 06 5b 00 00 00 01 00 00 00", "UnexpectedEnd", 10],
        ["82 06 5b 00 00 00 01 00 00 00 00", "TooLarge", 2],
        ["82 06 5a 7f ff ff f8", "UnexpectedEnd", 7],
        ["82 06 5a 7f ff ff f9", "TooLarge", 2],
        ["82 06 5a 80 00 00 00", "TooLarge", 2],
        ["82 06 40 00", "TrailingData", 3],
        ["82 06 41 ff 82 06 40", "TrailingData", 4],
    ] as const) {
        reject(hex(bytes), reason, at);
    }
    const full = Buffer.concat([hex("82 06 58 4c"), nirExample()]);
    for (let i = 0; i < full.length; ++i) reject(full.subarray(0, i), "UnexpectedEnd", i);
});

test("出力領域を確保できない場合も、入力を保持し、確保済みの領域を一度ずつ解放する", () => {
    const expected = { status: outOfMemory, bytes: Buffer.alloc(0), positions: [] };
    assert.deepEqual(exercise("encode", Buffer.alloc(0), 3, true), expected);
    const payload = nirExample();
    const wire = Buffer.concat([hex("82 06 58 4c"), payload]);
    assert.deepEqual(exercise("encode", payload, wire.length, true), expected);
    assert.deepEqual(exercise("decode", wire, payload.length, true), expected);
});

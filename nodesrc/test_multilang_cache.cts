#!/usr/bin/env node
// 保存形式を独立に組み立て、NEPL の出力、診断の位置、所有する領域の解放を調べる。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { checkWriteFailures }: import("./byte_builder_probe.cts").ByteBuilderProbe = require("./byte_builder_probe.cts");

const { compilerSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const sources = compilerSources("alloc/io/endian/little", "core/hash/fnv1a32");

const imports = String.raw`#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/ir/interpreter" as interpreter
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "compiler/ir/binary" as *
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "alloc/io/bytebuilder" as *
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
`;

function words(...values: number[]) {
    const bytes = Buffer.alloc(values.length * 4);
    values.forEach((v, i) => bytes.writeInt32LE(v, i * 4));
    return bytes;
}

type Span = [number, number, number];
const span: Span = [3, 7, 13];
function record(tag: number, operands: number[] = [], at: Span = span) {
    return Buffer.concat([Buffer.of(tag), words(...at, ...operands)]);
}

function seal(prefix: Buffer) {
    let check = 0x811c9dc5;
    for (const byte of prefix) check = Math.imul(check ^ byte, 16777619);
    return Buffer.concat([prefix, words(check | 0)]);
}

function packed(records: Buffer[], count = records.length) {
    const body = Buffer.concat(records);
    return seal(Buffer.concat([Buffer.of(78, 73, 82, 1), words(count, body.length), body]));
}

function packedParameters(arity: number, records: Buffer[]) {
    const body = Buffer.concat(records);
    return seal(Buffer.concat([Buffer.of(78, 73, 82, 2), words(records.length, body.length, arity), body]));
}

const input = record(0);
const constant = (value: number) => record(1, [value]);
const returned = (index: number) => record(10, [index]);
const identity = packed([input, returned(0)]);

// テスト用の返却値は保存形式のタグとは独立に定める。
const statuses = {
    ok: 0, invalidMagic: 1, unsupportedVersion: 2, invalidCount: 3, truncated: 4, lengthMismatch: 5,
    invalidTag: 6, checksumMismatch: 7, outOfMemory: 8, invalidOperation: 9, storage: 10,
    tooLarge: 11, missingInstruction: 12, missingReturn: 13, earlyReturn: 14, invalidSpan: 15,
    invalidReference: 16, expectedI32: 17, expectedBool: 18, divisionByZero: 19, overflow: 20, runtimeStorage: 21,
    invalidArity: 22, invalidInput: 23, argumentCount: 24,
} as const;

// 検査専用の外部関数にはバイト、診断の各フィールド、評価結果を整数で渡す。
const examine = imports + String.raw`#extern "test" "read" fn read %impure fn i32 i32
#extern "test" "capture" fn capture %impure fn i32 unit

fn report %impure fn CacheError i32 \error:
    match error:
        CacheError::InvalidMagic: ${statuses.invalidMagic}
        CacheError::UnsupportedVersion version:
            capture version
            ${statuses.unsupportedVersion}
        CacheError::InvalidArity count:
            capture count
            ${statuses.invalidArity}
        CacheError::InvalidCount count:
            capture count
            ${statuses.invalidCount}
        CacheError::Truncated size:
            capture size
            ${statuses.truncated}
        CacheError::LengthMismatch: ${statuses.lengthMismatch}
        CacheError::InvalidTag tag:
            capture tag.index
            capture tag.offset
            capture tag.value
            ${statuses.invalidTag}
        CacheError::ChecksumMismatch: ${statuses.checksumMismatch}
        CacheError::Buffer kind:
            match kind:
                StdErrorKind::OutOfMemory: ${statuses.outOfMemory}
                StdErrorKind::InvalidOperation: ${statuses.invalidOperation}
                _: ${statuses.storage}
        CacheError::TooLarge: ${statuses.tooLarge}
        CacheError::MissingInstruction index:
            capture index
            ${statuses.missingInstruction}
        CacheError::Verification diagnostic:
            capture diagnostic.index
            capture diagnostic.span.file_id
            capture diagnostic.span.start
            capture diagnostic.span.end
            match diagnostic.kind:
                IrErrorKind::MissingReturn: ${statuses.missingReturn}
                IrErrorKind::EarlyReturn: ${statuses.earlyReturn}
                IrErrorKind::InvalidSpan: ${statuses.invalidSpan}
                IrErrorKind::InvalidArity count:
                    capture count
                    ${statuses.invalidArity}
                IrErrorKind::InvalidInput index:
                    capture index
                    ${statuses.invalidInput}
                IrErrorKind::InvalidReference id:
                    capture id.index
                    ${statuses.invalidReference}
                IrErrorKind::ExpectedI32 id:
                    capture id.index
                    ${statuses.expectedI32}
                IrErrorKind::ExpectedBool id:
                    capture id.index
                    ${statuses.expectedBool}

fn inspect %impure fn &IrFunction i32 \function:
    match encode function:
        Result::Err error: report error
        Result::Ok output:
            let mut i 0
            while lt i (io_bytebuf_len &output):
                do:
                    capture (unwrap io_bytebuf_byte_at &output i)
                    set i add i 1
            io_bytebuf_free output
            match interpreter::evaluate function 42:
                Result::Ok value:
                    capture value
                    ${statuses.ok}
                Result::Err error:
                    capture error.index
                    capture error.span.file_id
                    capture error.span.start
                    capture error.span.end
                    match error.kind:
                        IrRuntimeErrorKind::DivisionByZero: ${statuses.divisionByZero}
                        IrRuntimeErrorKind::Overflow: ${statuses.overflow}
                        IrRuntimeErrorKind::ArgumentCount count:
                            capture count.expected
                            capture count.actual
                            ${statuses.argumentCount}
                        IrRuntimeErrorKind::Storage: ${statuses.runtimeStorage}

fn main %impure fn i32 i32 \size:
    let mut buffer unwrap_ok byte_builder_with_capacity size
    let mut i 0
    while lt i size:
        do:
            set buffer unwrap_ok byte_builder_push_u8 buffer (read i)
            set i add i 1
    let data unwrap_ok byte_builder_finish buffer
    let result decode &data
    io_bytebuf_free data
    match result:
        Result::Err error: report error
        Result::Ok function:
            let status inspect &function
            ir::free function
            status
`;

let decoder: { state: "pending" } | { state: "ready"; module: WebAssembly.Module } = { state: "pending" };

function check(bytes: Buffer, status: keyof typeof statuses, fields: number[] = [], failAt = 0) {
    if (decoder.state === "pending") {
        decoder = { state: "ready", module: compile(examine, { ...sources, ...allocatorFiles() }) };
    }
    const actual: number[] = [];
    const run = observe(decoder.module, bytes.length, failAt, {
        test: {
            read(i: number) { assert.ok(i >= 0 && i < bytes.length); return bytes[i]; },
            capture(n: number) { actual.push(n); },
        },
    });
    assert.equal(run.live.size, 0, "未解放の領域がある");
    assert.equal(run.result, statuses[status], bytes.toString("hex").slice(0, 120));
    assert.deepEqual(actual, fields);
    return run;
}

test("独立に書いたバイト列から全命令と UTF-8 の位置を復元し、再保存して同じバイト列を得る", () => {
    const bytes = packed([
        record(0, [], [0, 0, 0]), record(1, [-3], [2, 4, 7]),
        record(2, [0, 1]), record(3, [0, 1]), record(4, [0, 1]),
        record(5, [0, 1]), record(6, [0, 1]), record(7, [0, 1]), record(8, [1, 0]),
        record(9, [7, 2, 3]), record(9, [8, 9, 4]), record(10, [10], [2147483647, 2147483646, 2147483647]),
    ]);
    check(bytes, "ok", [...bytes, 45]);
    for (const value of [-2147483648, -32769, -1, 0, 1, 0x12345678, 2147483647]) {
        const data = packed([constant(value), returned(0)]);
        check(data, "ok", [...data, value]);
    }
    for (const [a, b, status] of [[42, 0, "divisionByZero"], [-2147483648, -1, "overflow"]] as const) {
        const data = packed([constant(a), constant(b), record(5, [0, 1], [9, 11, 14]), returned(2)]);
        check(data, status, [...data, 2, 9, 11, 14]);
    }
});

test("第 2 版の引数の個数と添字を復元し、呼び出しの個数の相違を区別する", () => {
    for (const count of [0, 2, 3, 4]) {
        const parameters = [input, record(11), record(12), record(13)].slice(0, count);
        const bytes = packedParameters(count, [...parameters, constant(42), returned(count)]);
        check(bytes, "argumentCount", [...bytes, 0, ...span, count, 1]);
        for (let n = 0; n < bytes.length; n++) {
            const run = check(bytes.subarray(0, n), "truncated", [n]);
            assert.equal(run.requests.length, Number(n > 0));
        }
        for (const stage of [2, 3]) {
            const run = check(bytes, "outOfMemory", [], stage);
            assert.equal(run.requests.length, stage);
        }
    }
    for (const arity of [-2147483648, -1, 5, 2147483647]) {
        const bytes = packedParameters(arity, [constant(0), returned(0)]);
        const run = check(bytes, "invalidArity", [arity]);
        assert.deepEqual(run.requests, [bytes.length]);
    }
    for (const [arity, tag, parameter] of [[0, 0, 0], [2, 12, 2], [3, 13, 3]]) {
        const bytes = packedParameters(arity, [record(tag), returned(0)]);
        check(bytes, "invalidInput", [0, ...span, parameter]);
    }
    const data = packedParameters(4, [record(13), returned(0)]);
    data[12] = 3;
    assert.deepEqual(check(data, "checksumMismatch").requests, [data.length]);
    check(packedParameters(4, [record(14), returned(0)]), "invalidTag", [0, 16, 14]);
});

test("ヘッダと各命令の長さを配列の確保前に検査する", () => {
    for (let length = 0; length < identity.length; ++length) {
        const run = check(identity.subarray(0, length), "truncated", [length]);
        assert.equal(run.requests.length, Number(length > 0));
    }
    for (const count of [-2147483648, -1, 3, 2147483647]) {
        const run = check(packed([input, returned(0)], count), "invalidCount", [count]);
        assert.deepEqual(run.requests, [identity.length]);
    }
    check(Buffer.concat([identity, Buffer.of(0)]), "lengthMismatch");
    check(packed([input, returned(0)], 0), "lengthMismatch");
    check(packed([record(0, [0]), returned(0)]), "lengthMismatch");
    check(packed([input, record(10, [0, 0])]), "lengthMismatch");
    check(packed([input, record(9, [0])]), "truncated", [identity.length - 4]);
    for (const payload of [-2147483648, -1, 2147483647]) {
        const bytes = Buffer.from(identity);
        bytes.writeInt32LE(payload, 8);
        if (payload < 0) check(bytes, "lengthMismatch");
        else check(bytes, "truncated", [bytes.length]);
    }
});

test("未知の版とタグ、検査値の不一致を区別し、破損時に命令列の領域を確保しない", () => {
    for (const index of [0, 1, 2]) {
        const bytes = Buffer.from(identity);
        bytes[index] ^= 0x80;
        check(bytes, "invalidMagic");
    }
    for (const version of [0, 3, 255]) {
        const bytes = Buffer.from(identity);
        bytes[3] = version;
        check(bytes, "unsupportedVersion", [version]);
    }
    for (const tag of [11, 12, 13, 14, 128, 255]) {
        const bytes = packed([input, record(tag, [0])]);
        const run = check(bytes, "invalidTag", [1, 25, tag]);
        assert.deepEqual(run.requests, [bytes.length]);
    }
    for (let index = 13; index < identity.length; ++index) {
        if (index === 25) continue;
        const bytes = Buffer.from(identity);
        bytes[index] ^= 1;
        const run = check(bytes, "checksumMismatch");
        assert.deepEqual(run.requests, [bytes.length]);
    }
});

test("検査値が一致しても型、参照順、返却命令、範囲の違反には検証器の診断を返す", () => {
    check(packed([]), "missingReturn", [0, 0, 0, 0]);
    check(packed([input]), "missingReturn", [1, 3, 13, 13]);
    check(packed([input, returned(0), returned(0)]), "earlyReturn", [1, ...span]);
    for (const at of [[-1, 0, 0], [0, -1, 0], [0, 7, 6]] as Span[]) {
        check(packed([record(0, [], at), returned(0)]), "invalidSpan", [0, ...at]);
    }
    for (const id of [-1, 1, 2, 2147483647]) {
        check(packed([input, record(2, [0, id]), returned(1)]), "invalidReference", [1, ...span, id]);
    }
    check(packed([input, record(7, [0, 0]), returned(1)]), "expectedI32", [2, ...span, 1]);
    check(packed([input, record(9, [0, 0, 0]), returned(1)]), "expectedBool", [1, ...span, 0]);
});

test("配列または出力領域の確保に失敗しても借用元と途中の領域を解放する", () => {
    const ok = check(identity, "ok", [...identity, 42]);
    assert.equal(ok.requests.length, 4);
    assert.equal(ok.requests[0], identity.length);
    assert.equal(ok.requests[2], identity.length);
    for (const stage of [2, 3]) {
        const failed = check(identity, "outOfMemory", [], stage);
        assert.deepEqual(failed.requests, ok.requests.slice(0, stage));
    }
});

test("各演算を復元した後の値と符号付き比較の順序を調べる", () => {
    for (const [tag, expected] of [[2, 37], [3, 47], [4, -210], [5, -8], [6, 2]]) {
        const data = packed([input, constant(-5), record(tag, [0, 1]), returned(2)]);
        check(data, "ok", [...data, expected]);
    }
    for (const [tag, right, expected] of [[7, 42, -1], [7, -42, 42], [8, 43, -1], [8, -1, 42]]) {
        const data = packed([input, constant(right), record(tag, [0, 1]), constant(-1),
                             record(9, [2, 3, 0]), returned(4)]);
        check(data, "ok", [...data, expected]);
    }
    const wide = packed([...Array.from({length: 257}, (_, i) => constant(i)), returned(256)]);
    check(wide, "ok", [...wide, 256]);
});

// 障害を入れた後も同じ借用元を再利用し、2 回目に元の定数と同じ値を得る。
const twice = imports + String.raw`
fn roundtrip %impure fn &IrFunction i32 \source:
    match encode source:
        Result::Err error:
            match error:
                CacheError::Buffer kind:
                    match kind:
                        StdErrorKind::InvalidOperation: -2
                        _: -3
                CacheError::LengthMismatch: -4
                _: -5
        Result::Ok data:
            let result decode &data
            io_bytebuf_free data
            match result:
                Result::Err _: -6
                Result::Ok function:
                    let first unwrap ir::get &function 0
                    ir::free function
                    match first.op:
                        IrOp::Const value: value
                        _: -7

fn main %impure fn i32 i32 \literal:
    let at IrSpan 0 0 1
    let code %Vec IrInstruction unwrap_ok v::with_capacity 2
    let code unwrap_ok v::push code (IrInstruction (IrOp::Const literal) at)
    let code unwrap_ok v::push code (IrInstruction (IrOp::Return (IrValueId 0)) at)
    let function unwrap_ok ir::verify code
    let first roundtrip &function
    let second roundtrip &function
    ir::free function
    if eq second literal first -8
`;

test("ホストを使わず、同じ検証済みの関数を 2 回保存し復元する", () => {
    const plain = compile(twice, sources);
    assert.deepEqual(WebAssembly.Module.imports(plain), []);
    const { main } = new WebAssembly.Instance(plain, {}).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(-2147483648), -2147483648);
    assert.equal(main(2147483647), 2147483647);
});

test("ヘッダ、タグ、位置、オペランド、検査値への書き込み失敗と長さの不一致から回復する", () => {
    checkWriteFailures(twice, sources, 42, [0, 1, 7, 12, 13, 26, 45, 46, 49], {
        invalidOperation: -2, lengthMismatch: -4,
    });
});

#!/usr/bin/env node
// NIR 第 4 版の交換例を、テキストの読み取りとバイナリの読み取りの両方から照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { checkWriteFailures }: import("./byte_builder_probe.cts").ByteBuilderProbe = require("./byte_builder_probe.cts");

type Trap = { trap: "divisionByZero" | "overflow"; index: number; start: number; end: number };
type Fixture = {
    name: string; fileId: number; source: string; canonical?: string;
    args: number[]; expected: number | Trap; hex: string;
};
type Span = [file: number, start: number, end: number];
const fixtures: { format: string; version: number; cases: Fixture[] } =
    require("../tests/compiler/ir_prefix_fixtures.json");
const shared = fixtures.cases.find(f => f.name === "shared");
assert.ok(shared);
assert.equal(shared.args.length, 1);
assert.equal(typeof shared.expected, "number");
const sharedBytes = Buffer.from(shared.hex, "hex");
const files = compilerSources("alloc/io/endian/little", "core/hash/fnv1a32");

function words(...values: number[]) {
    const out = Buffer.alloc(4 * values.length);
    values.forEach((n, i) => out.writeInt32LE(n, 4 * i));
    return out;
}

function seal(data: Buffer) {
    let hash = 0x811c9dc5;
    for (const byte of data) hash = Math.imul(hash ^ byte, 16777619);
    return Buffer.concat([data, words(hash | 0)]);
}

function frame(code: number[], spans: Span[], arity = 1) {
    const body = Buffer.concat([Buffer.from(code), words(...spans.flat())]);
    return seal(Buffer.concat([Buffer.of(78, 73, 82, 4), words(spans.length, body.length, arity), body]));
}

// 固定例には余分な束縛がない。評価順の命令への変換を経ず、出現順に語を符号化する。
const tags = new Map<string, number>([
    ["i32", 1], ["add", 2], ["sub", 3], ["mul", 4], ["div_s", 5], ["rem_s", 6],
    ["eq", 7], ["lt_s", 8], ["select", 9], ["return", 10], ["let", 23], ["ref", 24],
]);
function independent(source: string, file: number, arity: number) {
    const atoms = Array.from(source.matchAll(/\S+/g));
    const code: number[] = [], spans: Span[] = [], heads: number[] = [];
    for (let i = 0; i < atoms.length; ++i) {
        const first = atoms[i], name = first[0];
        let tag = tags.get(name);
        if (name === "arg") {
            const index = Number(atoms[++i][0]);
            assert.ok(index >= 0 && index < arity);
            tag = [0, 11, 12, 13][index];
        }
        assert.ok(tag !== undefined, name);
        code.push(tag);
        heads.push(tag);
        if (name === "i32" || name === "let" || name === "ref") code.push(...words(Number(atoms[++i][0])));
        if (name === "let" || name === "ref") continue;
        const last = atoms[i];
        spans.push([file, Buffer.byteLength(source.slice(0, first.index)),
            Buffer.byteLength(source.slice(0, last.index + last[0].length))]);
    }
    return { bytes: frame(code, spans, arity), heads };
}

test("固定した交換例の各語、即値、位置、全長、検査値が独立な符号化と一致する", () => {
    assert.equal(fixtures.format, "NIR");
    assert.equal(fixtures.version, 4);
    const heads = new Set<number>(), arities = new Set<number>();
    for (const f of fixtures.cases) {
        const result = independent(f.source, f.fileId, f.args.length);
        assert.equal(result.bytes.toString("hex"), f.hex, f.name);
        result.heads.forEach(tag => heads.add(tag));
        arities.add(f.args.length);
    }
    assert.deepEqual(heads, new Set([0, 11, 12, 13, ...tags.values()]));
    assert.deepEqual(arities, new Set([0, 1, 2, 3, 4]));
});

const imports = String.raw`#entry main
#target core
#no_prelude
#import "compiler/ir/prefix" as p
#import "compiler/ir/prefix" as { PrefixIrError }
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/ir/interpreter" as run
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "alloc/io/bytebuf" as *
#import "alloc/io/bytebuilder" as *
#import "alloc/collections/vec" as v
#import "core/result" as *
#import "core/option" as *
#import "core/math/i32" as *
`;

const statuses = {
    ok: 0, malformed: 1, checksum: 2, arity: 3, span: 4, binding: 5, reference: 6, unexpected: 7,
    truncated: 8, input: 9, expectedI32: 10, expectedBool: 11, storage: 12,
};
const cases = fixtures.cases.map((f, index) =>
    "        " + index + ": p::parse IrSignature " + f.args.length + " " + f.fileId + " " + JSON.stringify(f.source));
const harness = imports + String.raw`#extern "test" "read" fn read %impure fn i32 i32
#extern "test" "emit" fn emit %impure fn i32 impure fn i32 unit
#extern "test" "arg" fn argument %impure fn i32 i32
#extern "test" "details" fn details %impure fn void i32

fn position %impure fn IrSpan unit \s:
    emit 2 s.file_id
    emit 2 s.start
    emit 2 s.end

fn reject %impure fn PrefixIrError i32 \error:
    match error:
        PrefixIrError::Malformed offset:
            emit 2 offset
            ${statuses.malformed}
        PrefixIrError::Checksum: ${statuses.checksum}
        PrefixIrError::InvalidArity n:
            emit 2 n
            ${statuses.arity}
        PrefixIrError::InvalidSpan s:
            position s
            ${statuses.span}
        PrefixIrError::InvalidBinding s:
            position s
            ${statuses.binding}
        PrefixIrError::InvalidReference s:
            position s
            ${statuses.reference}
        PrefixIrError::Unexpected s:
            position s
            ${statuses.unexpected}
        PrefixIrError::Truncated s:
            position s
            ${statuses.truncated}
        PrefixIrError::Verification e:
            position e.span
            emit 2 e.index
            match e.kind:
                IrErrorKind::InvalidInput n:
                    emit 2 n
                    ${statuses.input}
                IrErrorKind::ExpectedI32 id:
                    emit 2 id.index
                    ${statuses.expectedI32}
                IrErrorKind::ExpectedBool id:
                    emit 2 id.index
                    ${statuses.expectedBool}
                _: -1
        PrefixIrError::Storage kind:
            match kind:
                StdErrorKind::OutOfMemory: ${statuses.storage}
                _: -2
        _: -3

fn transmit %impure fn i32 impure fn ByteBuf unit \stream\data:
    let mut i 0
    while lt i io_bytebuf_len &data:
        do:
            emit stream unwrap io_bytebuf_byte_at &data i
            set i add i 1
    io_bytebuf_free data

fn inspect %impure fn &IrFunction unit \f:
    transmit 1 unwrap_ok p::format f
    let n ir::arity f
    let args unwrap_ok v::filled n 0
    let mut i 0
    while lt i n:
        do:
            v::replace &args i argument i
            set i add i 1
    let result run::evaluate f &args
    v::free args
    emit 2 n
    match result:
        Result::Ok value:
            emit 2 0
            emit 2 value
        Result::Err error:
            match error.kind:
                IrRuntimeErrorKind::DivisionByZero: emit 2 1
                IrRuntimeErrorKind::Overflow: emit 2 2
                _: emit 2 -1
            emit 2 error.index
            position error.span

fn load_example %impure fn i32 Result IrFunction PrefixIrError \index:
    match index:
${cases.join("\n")}
        _: Result::Err PrefixIrError::Unsupported index

fn load_bytes %impure fn i32 Result IrFunction PrefixIrError \size:
    let mut out unwrap_ok byte_builder_with_capacity size
    let mut i 0
    while lt i size:
        do:
            set out unwrap_ok byte_builder_push_u8 out read i
            set i add i 1
    let data unwrap_ok byte_builder_finish out
    let result p::decode &data
    io_bytebuf_free data
    result

fn main %impure fn i32 i32 \input:
    let result if lt input 0:
        then: load_example sub -1 input
        else: load_bytes input
    match result:
        Result::Err error: reject error
        Result::Ok f:
            let status match p::encode &f:
                Result::Err error: reject error
                Result::Ok bytes:
                    transmit 0 bytes
                    if ne details 0:
                        then: inspect &f
                        else: unit
                    0
            ir::free f
            status
`;

let decoder: WebAssembly.Module | undefined;

// 負の入力は固定したテキスト、0 以上は復号するバイト数を表す。
// 確保失敗の検査では表示用の再整形と実行を省き、復元・保存のみを対象にする。
function exercise(input: number | Buffer, args?: number[], failAt = 0) {
    decoder ??= compile(harness, { ...files, ...allocatorFiles() });
    const streams: number[][] = [[], [], []];
    const run = observe(decoder, typeof input === "number" ? -1 - input : input.length, failAt, {
        test: {
            read(i: number) {
                assert.ok(Buffer.isBuffer(input) && i >= 0 && i < input.length);
                return input[i];
            },
            details() { return Number(args !== undefined); },
            arg(i: number) {
                assert.ok(args && i >= 0 && i < args.length);
                return args[i];
            },
            emit(stream: number, value: number) {
                if (stream !== 2) assert.ok(value >= 0 && value <= 255);
                streams[stream].push(value);
            },
        },
    });
    assert.equal(run.live.size, 0, "未解放の領域がある");
    return {
        status: run.result, requests: run.requests, frees: run.frees, fields: streams[2],
        bytes: Buffer.from(streams[0]), text: Buffer.from(streams[1]).toString("utf8"),
    };
}

test("テキストからの保存と固定バイト列からの復元で正規形、再出力、値と停止位置が一致する", () => {
    for (const [index, f] of fixtures.cases.entries()) {
        const expected = f.expected;
        const fields = typeof expected === "number" ? [f.args.length, 0, expected] :
            [f.args.length, expected.trap === "divisionByZero" ? 1 : 2,
                expected.index, f.fileId, expected.start, expected.end];
        for (const input of [index, Buffer.from(f.hex, "hex")]) {
            const out = exercise(input, f.args);
            const label = f.name + (typeof input === "number" ? " テキスト" : " バイナリ");
            assert.equal(out.status, statuses.ok, label);
            assert.equal(out.bytes.toString("hex"), f.hex, label);
            assert.equal(out.text, f.canonical ?? f.source, label);
            assert.deepEqual(out.fields, fields, label);
        }
    }
});

const at: Span = [8, 11, 14];
const spans = (n: number) => Array<Span>(n).fill(at);
const identity = frame([10, 0], spans(2));
function reject(bytes: Buffer, reason: Exclude<keyof typeof statuses, "ok" | "storage">, fields: number[]) {
    const actual = exercise(bytes);
    const label = bytes.toString("hex").slice(0, 84);
    assert.equal(actual.status, statuses[reason], label);
    assert.equal(actual.bytes.length, 0, label);
    assert.deepEqual(actual.fields, fields, label);
    if (reason === "malformed" || reason === "arity" || reason === "checksum") {
        // クライアントが入力を作るときに必要な領域以外を確保しない。
        assert.deepEqual(actual.requests, bytes.length ? [bytes.length] : [], label);
    }
}

test("第 4 版以外の識別子、途中の切断、余分な入力、件数と長さの矛盾を確保前に拒否する", () => {
    for (let n = 0; n < sharedBytes.length; ++n) reject(sharedBytes.subarray(0, n), "malformed", [n < 20 ? n : 8]);
    reject(Buffer.concat([sharedBytes, Buffer.of(0)]), "malformed", [8]);
    for (const version of [0, 1, 2, 3, 5, 255]) {
        const prefix = Buffer.from(identity.subarray(0, -4));
        prefix[3] = version;
        reject(seal(prefix), "malformed", [0]);
    }
    for (const offset of [0, 4, 8, 12]) {
        for (const n of [-2147483648, -1, 0, 1, 5, 2147483647]) {
            if (offset === 12 && n >= 0 && n <= 4) continue;
            const prefix = Buffer.from(identity.subarray(0, -4));
            prefix.writeInt32LE(n, offset);
            if (offset === 12) reject(seal(prefix), "arity", [n]);
            else reject(seal(prefix), "malformed", [offset]);
        }
    }
    reject(frame([10, 0, 0], spans(2)), "malformed", [4]);
    reject(frame([10, 1, ...words(42)], spans(3)), "malformed", [4]);
});

test("予約タグと不完全な即値を拒否し、検査値を更新していない破損を区別する", () => {
    for (const tag of [14, 15, 16, 17, 18, 19, 20, 21, 22, 25, 128, 255]) {
        reject(frame([10, tag], spans(2)), "malformed", [17]);
    }
    for (const tag of [1, 23, 24]) {
        for (let n = 0; n < 4; ++n) {
            reject(frame([10, 0, tag, ...words(-1).subarray(0, n)], spans(2)), "malformed", [18]);
        }
    }
    const example = frame([10, 1, ...words(1)], spans(2));
    // 引数の個数を 1 から 0 に変えても、この定数関数は型検査を通る。
    for (const i of [12, ...Array.from({ length: example.length - 18 }, (_, n) => n + 18)]) {
        const bytes = Buffer.from(example);
        bytes[i] ^= 1;
        reject(bytes, "checksum", []);
    }
});

test("検査値が一致しても式の欠落、余分な式、未定義の参照、不正な束縛と型を拒否する", () => {
    reject(frame([10, 2, 0], spans(3)), "truncated", [0, 19, 19]);
    reject(frame([10, 0, 0], spans(3)), "unexpected", at);
    reject(frame([10, 2, 0, 24, ...words(0)], spans(3)), "reference", [0, 19, 24]);
    for (const bad of [1, 2147483647, -2147483648, -1]) {
        reject(frame([23, ...words(bad), 0, 10, 24, ...words(0)], spans(2)), "binding", [0, 16, 21]);
        reject(frame([23, ...words(0), 0, 10, 24, ...words(bad)], spans(2)), "reference", [0, 23, 28]);
    }
    reject(frame([10, 0], spans(2), 0), "input", [...at, 0, 0]);
    reject(frame([10, 12], spans(2), 2), "input", [...at, 0, 2]);
    reject(frame([10, 7, 0, 0], spans(4)), "expectedI32", [...at, 3, 2]);
    reject(frame([10, 9, 0, 0, 0], spans(5)), "expectedBool", [...at, 3, 0]);
    for (const bad of [[-1, 0, 0], [2, -1, 0], [0, 4, 3]] as Span[]) {
        reject(frame([10, 0], [at, bad]), "span", bad);
    }
});

test("入力ファイルが異なる命令の位置を復元し、未使用の計算で先に発生した停止位置を保持する", () => {
    const first: Span = [77, 17, 22];
    const bytes = frame([23, ...words(2), 5, 0, 1, ...words(0), 10, 5, 1, ...words(-2147483648), 1, ...words(-1)],
        [first, [2, 3, 4], [3, 0, 2], [0, 0, 0], at, [1, 0, 11], [2147483647, 2147483646, 2147483647]]);
    const out = exercise(bytes, [42]);
    assert.equal(out.status, statuses.ok);
    assert.deepEqual(out.fields, [1, 1, 2, ...first]);
    assert.deepEqual(out.bytes, bytes);
});

test("命令番号が 1 バイトを超える束縛とその参照で上位バイトを保持する", () => {
    const source = "let 256 " + "add i32 1 ".repeat(128) + "arg 0 return add ref 256 ref 256";
    const { bytes } = independent(source, 513, 1);
    const out = exercise(bytes, [-107]);
    assert.equal(out.status, statuses.ok);
    assert.equal(out.text, source);
    assert.deepEqual(out.fields, [1, 0, 42]);
    assert.deepEqual(out.bytes, bytes);
});

test("復元と再保存の確保要求を一つずつ失敗させ、全ての作業領域の解放を確認する", () => {
    const baseline = exercise(sharedBytes);
    assert.equal(baseline.status, statuses.ok);
    assert.deepEqual(baseline.bytes, sharedBytes);
    assert.equal(baseline.requests[0], sharedBytes.length);
    assert.ok(baseline.requests.length > 2);
    for (let i = 2; i <= baseline.requests.length; ++i) {
        const failed = exercise(sharedBytes, undefined, i);
        assert.equal(failed.status, statuses.storage, "確保要求 " + i);
        assert.deepEqual(failed.requests, baseline.requests.slice(0, i));
        assert.equal(failed.frees, i - 1);
        assert.equal(failed.bytes.length, 0);
    }
});

const retry = imports + String.raw`
fn attempt %impure fn &IrFunction i32 \function:
    match p::encode function:
        Result::Err error:
            match error:
                PrefixIrError::Storage kind:
                    match kind:
                        StdErrorKind::InvalidOperation: 1
                        _: -1
                PrefixIrError::Malformed offset: if eq offset 8 2 -5
                _: -2
        Result::Ok bytes:
            let decoded p::decode &bytes
            io_bytebuf_free bytes
            let restored unwrap_ok decoded
            let result run::evaluate &restored ${shared.args[0]}
            ir::free restored
            if eq unwrap_ok result ${shared.expected} 0 -3

fn main %impure fn i32 i32 \_:
    let f unwrap_ok p::parse IrSignature 1 ${shared.fileId} ${JSON.stringify(shared.source)}
    let first attempt &f
    let second attempt &f
    ir::free f
    if eq second 0 first -4
`;

test("ホストなしで共有する式を二度保存し、書き込みに失敗した後も元の関数を再利用できる", () => {
    const plain = compile(retry, files);
    assert.deepEqual(WebAssembly.Module.imports(plain), []);
    const { main } = new WebAssembly.Instance(plain, {}).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(0), 0);
    checkWriteFailures(retry, files, 0, Array.from({ length: sharedBytes.length }, (_, i) => i),
        { invalidOperation: 1, lengthMismatch: 2 });
});

test("交換用の前置式と検査用の NEPL ソースを丸括弧なしで記述する", () => {
    for (const delimiter of String.fromCodePoint(40, 41, 0xff08, 0xff09, 0xfe59, 0xfe5a)) {
        assert.ok(!harness.includes(delimiter), "harness");
        assert.ok(!retry.includes(delimiter), "retry");
    }
});

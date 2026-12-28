#!/usr/bin/env node
// 共通 IR のテキストとバイナリについて、命令の順序、参照先、位置、評価結果を照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources, mixedSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const { checkWriteFailures }: import("./byte_builder_probe.cts").ByteBuilderProbe = require("./byte_builder_probe.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

type Trap = { kind: "zero" | "overflow"; index: number };
type Example = { source: string; args: number[]; expected: number | Trap; canonical?: string; mixed?: boolean };
const shared = "let 2 mul arg 0 i32 3 return add ref 2 ref 2";
const valid: Example[] = [
    { source: "return add mul arg 0 i32 3 i32 1", args: [8], expected: 25 },
    { source: shared, args: [7], expected: 42 },
    { source: "return arg 0", args: [42, 7, 6, 2], expected: 42 },
    { source: "let 0 arg 0 let 1 arg 1 let 2 add ref 0 ref 1 let 3 sub ref 2 ref 0 return mul ref 3 ref 2",
        args: [4, 7], expected: 77, canonical: "let 0 arg 0 let 2 add ref 0 arg 1 return mul sub ref 2 ref 0 ref 2" },
    { source: "let 0 arg 0 return ref 0", args: [-6], expected: -6, canonical: "return arg 0" },
    { source: "let 0 arg 0 let 1 arg 1 return sub ref 1 ref 0", args: [3, 10], expected: 7,
        canonical: "let 0 arg 0 return sub arg 1 ref 0" },
    { source: "let 0 arg 0 let 1 arg 1 return select lt_s ref 1 ref 0 ref 0 ref 1", args: [5, -7], expected: 5 },
    { source: "let 2 eq arg 0 arg 1 return select ref 2 arg 2 arg 3", args: [7, 4, 8, 9], expected: 9,
        canonical: "return select eq arg 0 arg 1 arg 2 arg 3" },
    { source: " \treturn   add\ni32 +02147483647 i32 1 \r\n", args: [], expected: -2147483648,
        canonical: "return add i32 2147483647 i32 1" },
    { source: "return div_s i32 -8 arg 2", args: [80, 71, 3], expected: -2 },
    { source: "return rem_s i32 -2147483648 i32 -1", args: [], expected: 0 },
    { source: "return " + "add i32 1 ".repeat(128) + "arg 0", args: [-86], expected: 42 },
    { source: "return div_s i32 -2147483648 i32 -1", args: [], expected: { kind: "overflow", index: 2 } },
    { source: "return rem_s i32 1 i32 0", args: [], expected: { kind: "zero", index: 2 } },
    // 未使用の値と選択されない側の値も、定義した順序に従って評価する。
    { source: "let 2 div_s i32 1 arg 0 return i32 42", args: [0], expected: { kind: "zero", index: 2 } },
    { source: "return select eq i32 1 i32 1 i32 42 div_s i32 7 i32 0", args: [], expected: { kind: "zero", index: 6 } },
    { source: "let 2 div_s i32 1 i32 0 return div_s i32 -2147483648 i32 -1", args: [],
        expected: { kind: "zero", index: 2 } },
    { source: "add 色 0 0 add 250 10 1", args: [8], mixed: true, expected: 5 },
    { source: "add byte minus 10 3 minus 2", args: [9], mixed: true, expected: 5 },
    { source: "add byte add 250 low add x 3 1", args: [7], mixed: true, expected: 5 },
];

const problems = {
    unknown: 1, integer: 2, unexpected: 3, truncated: 4, reference: 5, binding: 6, span: 7,
    arity: 8, input: 9, expectedI32: 10, expectedBool: 11,
};
type Invalid = [source: string, reason: keyof typeof problems, start: number, end: number,
    index?: number, operand?: number, arity?: number, file?: number];
const invalid: Invalid[] = [
    ["", "truncated", 0, 0],
    [" \t\r\n", "truncated", 4, 4],
    ["return ", "truncated", 7, 7],
    ["return add i32 1", "truncated", 16, 16],
    ["return arg \t", "truncated", 12, 12],
    ["let 0 i32 1", "truncated", 11, 11],
    ["return i32 -2147483649", "integer", 11, 22],
    ["return arg -1", "integer", 11, 13],
    ["return 演算", "unknown", 7, 13],
    ["return ref 0", "reference", 7, 12],
    ["let 0 ref 1 let 1 arg 0 return ref 0", "reference", 6, 11],
    ["return add arg 0 ref 0", "reference", 17, 22],
    ["let 1 arg 0 return ref 1", "binding", 0, 5],
    ["let 0 arg 0 let 0 ref 0 return ref 0", "binding", 12, 17],
    ["i32 42", "unexpected", 0, 6],
    ["return return arg 0", "unexpected", 7, 13],
    ["return arg 0 i32 1", "unexpected", 13, 18],
    ["return arg 0 return i32 1", "unexpected", 13, 19],
    ["return arg 1", "input", 7, 12, 0, 1],
    ["return eq arg 0 i32 0", "expectedI32", 0, 6, 3, 2],
    ["return add eq arg 0 i32 0 i32 8", "expectedI32", 7, 10, 4, 2],
    ["return select arg 0 i32 1 i32 2", "expectedBool", 7, 13, 3, 0],
    ["return select eq i32 1 i32 1 i32 7 lt_s i32 1 i32 0", "expectedI32", 7, 13, 7, 6],
    ["return arg 0", "arity", 0, 0, -1, 5, 5],
    ["return arg 0", "span", 0, 0, -1, -1, 1, -3],
];

const arms = [...valid.map(v => v.source), ...invalid.map(v => v[0])].map((source, i) =>
    "        " + i + ": " + JSON.stringify(source));
const files = { ...compilerSources("alloc/io/endian/little", "core/hash/fnv1a32"), ...mixedSources() };

const harness = String.raw`#entry main
#target core
#no_prelude
#import "compiler/ir/prefix" as p
#import "compiler/ir/prefix" as { PrefixIrError }
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/ir/interpreter" as run
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "compiler/backend/wasm" as wasm
#import "../examples/compiler/mixed/frontend" as mixed
#import "alloc/collections/vec" as v
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math/i32" as *
#import "core/test" as { assert, assert_eq }
#extern "test" "input" fn input %impure fn i32 i32
#extern "test" "byte" fn capture %impure fn i32 impure fn i32 unit
#extern "test" "instruction" fn instruction %impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "span" fn position %impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "trap" fn trap_span %impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "value" fn value %impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "error" fn report %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit

fn example %fn i32 str \index:
    match index:
${arms.join("\n")}
        _: ""

fn failure %impure fn i32 impure fn IrSpan unit \code\span:
    report code -1 -1 span.file_id span.start span.end

fn reject %impure fn PrefixIrError unit \error:
    match error:
        PrefixIrError::UnknownToken s: failure 1 s
        PrefixIrError::InvalidInteger s: failure 2 s
        PrefixIrError::Unexpected s: failure 3 s
        PrefixIrError::Truncated s: failure 4 s
        PrefixIrError::InvalidReference s: failure 5 s
        PrefixIrError::InvalidBinding s: failure 6 s
        PrefixIrError::InvalidSpan s: failure 7 s
        PrefixIrError::InvalidArity n: report 8 -1 n 0 0 0
        PrefixIrError::Verification e:
            let s e.span
            match e.kind:
                IrErrorKind::InvalidInput n: report 9 e.index n s.file_id s.start s.end
                IrErrorKind::ExpectedI32 id: report 10 e.index id.index s.file_id s.start s.end
                IrErrorKind::ExpectedBool id: report 11 e.index id.index s.file_id s.start s.end
                _: failure -1 s
        _: failure -2 IrSpan 0 0 0

fn binary %fn IrBinaryOp i32 \kind:
    match kind:
        IrBinaryOp::Add: 2
        IrBinaryOp::Sub: 3
        IrBinaryOp::Mul: 4
        IrBinaryOp::DivS: 5
        IrBinaryOp::RemS: 6
        IrBinaryOp::Eq: 7
        IrBinaryOp::LtS: 8

fn record %impure fn IrOp unit \op:
    match op:
        IrOp::Input n: instruction 0 n 0 0
        IrOp::Const n: instruction 1 n 0 0
        IrOp::Binary b: instruction binary b.kind b.left.index b.right.index 0
        IrOp::Select c: instruction 9 c.condition.index c.when_true.index c.when_false.index
        IrOp::Return id: instruction 10 id.index 0 0
        _: instruction -1 0 0 0

fn inspect %impure fn &IrFunction impure fn i32 unit \function\stage:
    let mut index 0
    while lt index ir::len function:
        do:
            let ins unwrap ir::get function index
            let s ins.span
            position stage s.file_id s.start s.end
            record ins.op
            set index add index 1
    let args unwrap_ok v::filled ir::arity function 0
    let mut i 0
    while lt i ir::arity function:
        do:
            v::replace &args i input i
            set i add i 1
    let result run::evaluate function &args
    v::free args
    match result:
        Result::Ok n: value stage 0 n
        Result::Err e:
            let kind match e.kind:
                IrRuntimeErrorKind::DivisionByZero: 1
                IrRuntimeErrorKind::Overflow: 2
                _: -1
            let s e.span
            trap_span stage s.file_id s.start s.end
            value stage kind e.index

fn transmit %impure fn i32 impure fn &ByteBuf unit \key\data:
    let mut i 0
    while lt i io_bytebuf_len data:
        do:
            capture key unwrap io_bytebuf_byte_at data i
            set i add i 1

fn restore %impure fn &IrFunction IrFunction \function:
    let data unwrap_ok p::encode function
    let restored unwrap_ok p::decode &data
    assert_eq ir::arity function ir::arity &restored
    let saved unwrap_ok p::encode &restored
    assert eq &data &saved
    io_bytebuf_free saved
    io_bytebuf_free data
    restored

fn check %impure fn IrFunction unit \function:
    inspect &function 0
    let formatted unwrap_ok p::format &function
    transmit 0 &formatted
    let signature IrSignature ir::arity &function
    let text unwrap_ok from_utf8 formatted
    let parsed unwrap_ok p::parse signature 37 text
    inspect &parsed 1
    let restored restore &function
    inspect &restored 2
    ir::free restored
    let reparsed restore &parsed
    inspect &reparsed 3
    let output unwrap_ok p::format &parsed
    transmit 1 &output
    io_bytebuf_free output
    let module unwrap_ok wasm::emit &parsed
    transmit 2 &module
    io_bytebuf_free module
    let regenerated unwrap_ok wasm::emit &reparsed
    transmit 3 &regenerated
    io_bytebuf_free regenerated
    ir::free reparsed
    ir::free parsed
    ir::free function

fn main %impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32 \index\arity\file\language:
    let source example index
    if eq language 1:
        then: check unwrap_ok mixed::compile file source
        else:
            match p::parse IrSignature arity file source:
                Result::Ok function: check function
                Result::Err error: reject error
    0
`;

type Op = [code: number, left: number, right: number, third: number];
type Span = [file: number, start: number, end: number];
type ErrorReport = [kind: number, index: number, operand: number, ...Span];
type Trace = { ops: Op[]; spans: Span[]; traps: Span[]; results: number[][] };
let compiler: WebAssembly.Module | undefined;

function execute(index: number, args: number[], arity: number, file: number, mixed = false) {
    compiler ??= compile(harness, files);
    const bytes: number[][] = [[], [], [], []];
    const traces: Trace[] = Array.from({ length: 4 }, () => ({ ops: [], spans: [], traps: [], results: [] }));
    const errors: ErrorReport[] = [];
    let stage = -1;
    const { main } = new WebAssembly.Instance(compiler, {
        test: {
            input(i: number) {
                assert.ok(i >= 0 && i < args.length);
                return args[i];
            },
            byte(key: number, n: number) {
                assert.ok(n >= 0 && n <= 255);
                bytes[key].push(n);
            },
            span(key: number, ...entry: Span) {
                stage = key;
                traces[stage].spans.push(entry);
            },
            instruction(...op: Op) {
                assert.ok(op[0] >= 0, "前置形式の対象外の命令が含まれる");
                traces[stage].ops.push(op);
            },
            trap(key: number, ...entry: Span) { traces[key].traps.push(entry); },
            value(key: number, status: number, n: number) { traces[key].results.push([status, n]); },
            error(...entry: ErrorReport) { errors.push(entry); },
        },
    }).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(index, arity, file, +mixed), 0);
    return { bytes, traces, errors };
}

test("前置記法の再解析とバイナリの復元で命令順、参照先、返値、最初のトラップを保つ", () => {
    for (const [index, { source, args, expected, mixed, canonical }] of valid.entries()) {
        const { bytes, traces, errors } = execute(index, args, args.length, 7, mixed);
        assert.deepEqual(errors, [], source);
        const [original, parsed, restored, reparsed] = traces;
        assert.deepEqual(restored, original, source);
        assert.deepEqual(reparsed, parsed, source);
        assert.deepEqual(bytes[3], bytes[2], source);
        assert.deepEqual(parsed.ops, original.ops, source);
        assert.deepEqual(parsed.results, original.results, source);
        assert.deepEqual(bytes[1], bytes[0], source);
        const text = Buffer.from(bytes[0]).toString("utf8");
        if (!mixed) assert.equal(text, canonical ?? source, source);
        assert.equal(text.trim(), text, source);
        assert.match(text, /^(?:let|return) [a-z0-9_-]+(?: [a-z0-9_-]+)*$/, source);
        if (source === shared) {
            assert.deepEqual(original.ops, [[0, 0, 0, 0], [1, 3, 0, 0], [4, 0, 1, 0], [2, 2, 2, 0], [10, 3, 0, 0]]);
            assert.deepEqual(original.spans, [[7, 10, 15], [7, 16, 21], [7, 6, 9], [7, 29, 32], [7, 22, 28]]);
        }
        if (mixed && source.includes("色")) {
            assert.ok(original.spans.some(([file, start, end]) => file === 7 && start === 4 && end === 7), source);
        }
        for (const [file, start, end] of original.spans) {
            assert.equal(file, 7, source);
            assert.ok(0 <= start && start < end && end <= Buffer.byteLength(source), source);
        }
        for (const [file, start, end] of parsed.spans) {
            assert.equal(file, 37, source);
            assert.ok(0 <= start && start < end && end <= text.length, source);
        }
        const module = new WebAssembly.Module(Uint8Array.from(bytes[2]));
        assert.deepEqual(WebAssembly.Module.imports(module), []);
        const { main } = new WebAssembly.Instance(module).exports;
        assert.ok(typeof main === "function");
        assert.equal(main.length, args.length, source);
        if (typeof expected === "number") {
            assert.deepEqual(original.results, [[0, expected]], source);
            assert.deepEqual(original.traps, [], source);
            assert.deepEqual(parsed.traps, [], source);
            assert.equal(main(...args), expected, source);
        } else {
            assert.deepEqual(original.results, [[expected.kind === "zero" ? 1 : 2, expected.index]], source);
            assert.deepEqual(original.traps, [original.spans[expected.index]], source);
            assert.deepEqual(parsed.traps, [parsed.spans[expected.index]], source);
            assert.throws(() => main(...args), WebAssembly.RuntimeError, source);
        }
    }
});

test("字句、前置式、束縛、型の失敗について種類、命令番号、参照先、バイト位置を照合する", () => {
    for (const [index, [source, reason, start, end, at = -1, operand = -1, arity = 1, file = 7]] of invalid.entries()) {
        const { errors, traces } = execute(valid.length + index, [], arity, file);
        assert.deepEqual(errors, [[problems[reason], at, operand, reason === "arity" ? 0 : file, start, end]], source);
        assert.equal(traces[0].ops.length, 0, source);
    }
});

// 正常な長い入力では複数回の拡張、字句の失敗では部分的な語列、
// 構文と型の失敗では作業表および未検証の命令列の解放を確認する。
const allocationCases: [source: string, expected: number][] = [
    [shared, 0],
    ["return " + "add arg 0 ".repeat(80) + "i32 -2147483648", 0],
    ["return " + "add arg 0 ".repeat(80) + "未知", 10],
    ["return i32 2147483648", 11],
    ["return arg 0 i32 1", 12],
    ["return add arg 0", 13],
    ["return i32 ", 13],
    ["return ref 0", 14],
    ["let 1 arg 0 return ref 1", 15],
    ["return select arg 0 arg 0 arg 0", 16],
    ["", 13],
];

const allocationHarness = String.raw`#entry main
#target core
#no_prelude
#import "compiler/ir/prefix" as p
#import "compiler/ir/prefix" as { PrefixIrError }
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/ir/model" as { IrSignature }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn example %fn i32 str \index:
    match index:
${allocationCases.map(([source], i) => "        " + i + ": " + JSON.stringify(source)).join("\n")}
        _: ""

fn code %fn PrefixIrError fn i32 i32 \error\stage:
    match error:
        PrefixIrError::Storage kind:
            match kind:
                StdErrorKind::OutOfMemory: stage
                _: -1
        PrefixIrError::UnknownToken _: 10
        PrefixIrError::InvalidInteger _: 11
        PrefixIrError::Unexpected _: 12
        PrefixIrError::Truncated _: 13
        PrefixIrError::InvalidReference _: 14
        PrefixIrError::InvalidBinding _: 15
        PrefixIrError::Verification _: 16
        _: -2

fn save %impure fn &IrFunction i32 \function:
    match p::format function:
        Result::Err e: code e 2
        Result::Ok data:
            io_bytebuf_free data
            0

fn main %impure fn i32 i32 \index:
    match p::parse IrSignature 1 7 example index:
        Result::Err e: code e 1
        Result::Ok function:
            let status save &function
            ir::free function
            status
`;

test("語列、作業表、命令列、出力の各確保を個別に失敗させ、確保済みの領域をすべて解放する", () => {
    const module = compile(allocationHarness, { ...files, ...allocatorFiles() });
    const stages = new Set<number>();
    for (const [input, [source, expected]] of allocationCases.entries()) {
        const baseline = observe(module, input);
        assert.equal(baseline.result, expected, source);
        assert.equal(baseline.live.size, 0, source);
        assert.equal(baseline.frees, baseline.requests.length, source);
        if (source.length === 0) assert.equal(baseline.requests.length, 0);
        else assert.ok(baseline.requests.length > 0);
        for (let at = 1; at <= baseline.requests.length; ++at) {
            const label = "入力 " + input + " の確保要求 " + at;
            const failure = observe(module, input, at);
            assert.ok(failure.result >= 1 && failure.result <= 2, label);
            assert.equal(failure.live.size, 0, label);
            assert.equal(failure.requests.length, at, label);
            assert.equal(failure.frees, at - 1, label);
            stages.add(failure.result);
        }
    }
    assert.deepEqual(stages, new Set([1, 2]));
});

// 初回の出力だけに障害を注入し、同じ関数から再び全バイトを取得できることを検査する。
const retryHarness = String.raw`#entry main
#target core
#no_prelude
#import "compiler/ir/prefix" as p
#import "compiler/ir/prefix" as { PrefixIrError }
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/ir/model" as { IrSignature }
#import "alloc/io/bytebuf" as bytes
#import "core/math/i32/compare" as *
#import "core/result" as *

fn attempt %impure fn &IrFunction i32 \function:
    match p::format function:
        Result::Ok buffer:
            let correct bytes::eq &buffer "${shared}"
            bytes::io_bytebuf_free buffer
            if correct 0 -1
        Result::Err error:
            match error:
                PrefixIrError::Storage kind:
                    match kind:
                        StdErrorKind::InvalidOperation: 1
                        _: -2
                _: -3

fn main %impure fn i32 i32 \_:
    let function unwrap_ok p::parse IrSignature 1 7 "${shared}"
    let first attempt &function
    let retry attempt &function
    ir::free function
    if eq retry 0 first -4
`;

test("各区切りの書き込み失敗と欠落を検出し、解放後に同じ関数を再出力できる", () => {
    const offsets = Array.from(shared.matchAll(/ /g), m => m.index);
    checkWriteFailures(retryHarness, files, 0, offsets, { invalidOperation: 1, lengthMismatch: 1 });
});

test("前置記法の実装と検査用の NEPL ソースに丸括弧を使用しない", () => {
    const delimiters = String.fromCodePoint(40, 41, 0xff08, 0xff09, 0xfe59, 0xfe5a);
    const prefix = Object.entries(files).filter(([file]) => file.startsWith("/stdlib/compiler/ir/prefix"));
    assert.ok(prefix.length > 0);
    for (const [file, source] of [...prefix, ["harness", harness], ["allocationHarness", allocationHarness], ["retryHarness", retryHarness]]) {
        for (const delimiter of delimiters) assert.ok(!source.includes(delimiter), file);
    }
});

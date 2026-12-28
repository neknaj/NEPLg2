#!/usr/bin/env node
// Wide と Byte の境界で語の意味と引数の個数を決定し、同じ関数を参照実行器と Wasm で検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources, mixedSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");

const example = mixedSources();
const files = { ...compilerSources(), ...example };
const inputs = [
    0, 1, -1, 7, 255, 256, 257, -255, -256, -257, 2147483647, -2147483648, 0x12345678, -0x12345678,
];

type Example = [expression: string, expected: (x: number) => number];
const valid: Example[] = [
    ["ifzero 0 42 div 1 0", () => 42],
    ["ifzero 1 div 1 0 42", () => 42],
    ["ifzero x 42 div 42 x", x => x === 0 ? 42 : (42 / x) | 0],
    ["ifzero add x 1 42 div 42 add x 1", x => x === -1 ? 42 : (42 / ((x + 1) | 0)) | 0],
    ["ifzero ifzero x 1 0 minus x byte add 250 low x", x => x === 0 ? 250 : -x | 0],
    ["ifzero x ifzero 1 div 1 0 42 ifzero x div 1 0 41", x => x === 0 ? 42 : 41],
    ["add ifzero x 1 2 ifzero x 3 4", x => x === 0 ? 4 : 6],
    ["色 low ifzero x 255 128 2 low ifzero 0 add x 1 div 1 0", x => (x === 0 ? 0xff0200 : 0x800200) | ((x + 1) & 255)],
    ["byte low ifzero 1 div -2147483648 -1 byte minus 0 1", () => 255],
    ["div -77 4", () => -19],
    ["add 色 0 0 add 250 10 1", () => 5],
    ["add byte minus 10 3 minus 2", () => 5],
    ["add byte add 250 low add 7 3 1", () => 5],
    ["add byte add 250 low add x 3 1", x => ((250 + x + 3) & 255) + 1],
    ["x", x => x],
    ["minus x", x => -x | 0],
    ["add x x", x => (x + x) | 0],
    ["add minus minus 5 7", () => 12],
    ["byte low x", x => x & 255],
    ["byte minus 0 low x", x => -x & 255],
    ["byte minus 0 255", () => 1],
    ["byte minus 255 0", () => 255],
    ["byte add 255 255", () => 254],
    ["byte +255", () => 255],
    ["byte -0", () => 0],
    ["色 1 2 3", () => 0x010203],
    ["色 255 255 255", () => 0xffffff],
    [" 色\tlow x\r\nlow add x 1 low minus x\n", x => ((x & 255) << 16) | (((x + 1) & 255) << 8) | (-x & 255)],
    ["-2147483648", () => -2147483648],
    ["+2147483647", () => 2147483647],
    ["add -2147483648 -1", () => 2147483647],
    ["byte low minus -2147483648", () => 0],
    ["add 100 byte minus low x low add x 1", () => 355],
    ["minus byte minus low x low minus x", x => -((2 * x) & 255) | 0],
    ["minus ".repeat(96) + "x", x => x],
    ["色 add 0 120 minus 0 1 low add x 3", x => 0x78ff00 + ((x + 3) & 255)],
];

// 診断に対応する語を、ファイル先頭からの UTF-8 バイト位置で指定する。
const reasons = {
    empty: 1, missing: 2, extra: 3, invalidSpan: 4, unknownWide: 10, unknownByte: 11, byteRange: 12,
    positiveOverflow: 13, negativeOverflow: 14, missingDigits: 15, invalidDigit: 16, radixPrefix: 17,
};
type Missing = [context: number, index: number, parentStart: number, parentEnd: number];
type Invalid = [expression: string, reason: keyof typeof reasons, start: number, end: number, missing?: Missing];
const invalid: Invalid[] = [
    ["ifzero 0 42", "missing", 11, 11, [0, 2, 0, 6]],
    ["ifzero 0 42 bad", "unknownWide", 12, 15],
    ["ifzero 0 42 byte 256", "byteRange", 17, 20],
    ["byte ifzero 0 42 0", "unknownByte", 5, 11],
    ["byte div 0 42", "unknownByte", 5, 8],
    ["", "empty", 0, 0],
    [" \t\r\n", "empty", 4, 4],
    ["add", "missing", 3, 3, [0, 0, 0, 3]],
    ["add 1 ", "missing", 6, 6, [0, 1, 0, 3]],
    ["色 1 2", "missing", 7, 7, [1, 2, 0, 3]],
    ["add byte minus 10", "missing", 17, 17, [1, 1, 9, 14]],
    ["add byte minus 10 3", "missing", 19, 19, [0, 1, 0, 3]],
    ["x x", "extra", 2, 3],
    ["byte minus 1 2 x", "extra", 15, 16],
    ["x 3雪", "extra", 2, 6],
    ["wide x", "unknownWide", 0, 4],
    ["low x", "unknownWide", 0, 3],
    ["byte wide x", "unknownByte", 5, 9],
    ["byte x", "unknownByte", 5, 6],
    ["色 0 x 1", "unknownByte", 6, 7],
    ["byte 256", "byteRange", 5, 8],
    ["色 0 0 -1", "byteRange", 8, 10],
    ["色 -100 0 0", "byteRange", 4, 8],
    ["2147483648", "positiveOverflow", 0, 10],
    ["-2147483649", "negativeOverflow", 0, 11],
    ["+", "missingDigits", 0, 1],
    ["byte -", "missingDigits", 5, 6],
    ["色 0 1雪 2", "invalidDigit", 7, 10],
    ["add 1 2あ", "invalidDigit", 7, 10],
    ["色 0 123x 2", "invalidDigit", 9, 10],
    ["色 0 +0x10 2", "radixPrefix", 8, 9],
    ["byte -𝟙", "invalidDigit", 6, 10],
    ["色 1 minus 7", "missing", 13, 13, [1, 1, 6, 11]],
    ["色相 1 2 3", "unknownWide", 0, 6],
    ["byte low", "missing", 8, 8, [0, 0, 5, 8]],
    ["色 1 2 3 4", "extra", 10, 11],
];

type Trap = "zero" | "overflow";
type TrapCase = [source: string, expected: (x: number) => number | Trap, occurrence: (x: number) => number];
const faults: TrapCase[] = [
    ["ifzero x ".repeat(128) + "42" + " div 1 0".repeat(128), x => x === 0 ? 42 : "zero", () => 127],
    ["ifzero x div 1 0 42", x => x === 0 ? "zero" : 42, () => 0],
    ["ifzero x 42 div 1 0", x => x === 0 ? 42 : "zero", () => 0],
    ["ifzero x div -2147483648 -1 div 2 0", x => x === 0 ? "overflow" : "zero", x => x === 0 ? 0 : 1],
    ["ifzero div 1 0 div -2147483648 -1 div 1 0", () => "zero", () => 0],
    ["色 low ifzero x div 3 0 1 2 3", x => x === 0 ? "zero" : 0x010203, () => 0],
    ["ifzero x ifzero 1 div 2 0 div 1 0 23", x => x === 0 ? "zero" : 23, () => 1],
    ["add ifzero x div 1 0 0 div -2147483648 -1", x => x === 0 ? "zero" : "overflow", x => x === 0 ? 0 : 1],
];

const arms = [...valid, ...invalid, ...faults].map(([text], i) => "        " + i + ": " + JSON.stringify(text));

const harness = String.raw`#entry main
#target core
#no_prelude
#import "../examples/compiler/mixed/frontend" as mixed
#import "../examples/compiler/mixed/frontend" as { MixedErrorKind }
#import "compiler/syntax/prefix" as { PrefixErrorKind }
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/interpreter" as run
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "compiler/backend/wasm" as wasm
#import "core/str/integer/parse" as { IntegerParseError }
#import "core/result" as *
#import "core/option" as *
#import "core/math/i32" as *
#import "alloc/io/bytebuf" as *
#extern "test" "parameter" fn parameter %impure fn i32 i32
#extern "test" "trap" fn stopped %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "value" fn record_value %impure fn i32 unit
#extern "test" "byte" fn capture %impure fn i32 unit
#extern "test" "op" fn trace %impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "missing" fn missing %impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "error" fn diagnostic %impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit

fn reason %impure fn MixedErrorKind i32 \kind:
    match kind:
        MixedErrorKind::UnknownToken language: add 10 language
        MixedErrorKind::ByteOutOfRange _: 12
        MixedErrorKind::InvalidInteger value:
            match value:
                IntegerParseError::PositiveOverflow: 13
                IntegerParseError::NegativeOverflow: 14
                IntegerParseError::SignWithoutDigits: 15
                IntegerParseError::InvalidDigit _: 16
                IntegerParseError::UnexpectedPrefix _: 17
                _: 18
        MixedErrorKind::Prefix error:
            match error.kind:
                PrefixErrorKind::EmptyExpression _: 1
                PrefixErrorKind::MissingChild slot:
                    let span slot.parent.span
                    missing slot.context slot.index span.start span.end
                    2
                PrefixErrorKind::ExtraInput: 3
                PrefixErrorKind::InvalidSpan: 4
                PrefixErrorKind::Storage _: 5
        MixedErrorKind::Compose _: 20
        MixedErrorKind::Storage _: 21
        MixedErrorKind::InvalidIr _: 22

fn opcode %fn IrOp i32 \op:
    match op:
        IrOp::Input _: 0
        IrOp::If _: 10
        IrOp::Else _: 11
        IrOp::End _: 12
        IrOp::Return _: 1
        IrOp::Const _: 2
        IrOp::Binary b:
            match b.kind:
                IrBinaryOp::Add: 3
                IrBinaryOp::Sub: 4
                IrBinaryOp::Mul: 5
                IrBinaryOp::RemS: 6
                _: 7
        _: 8

fn expression %fn i32 str \i:
    match i:
${arms.join("\n")}
        _: ""

fn main %impure fn i32 impure fn i32 impure fn i32 i32 \index\count\file:
    match mixed::compile file expression index:
        Result::Err error:
            diagnostic reason error.kind error.span.file_id error.span.start error.span.end
            -1
        Result::Ok f:
            let mut i 0
            while lt i ir::len &f:
                do:
                    let instruction unwrap ir::get &f i
                    let span instruction.span
                    trace opcode instruction.op span.file_id span.start span.end
                    set i add i 1
            let bytes unwrap_ok wasm::emit &f
            let arity ir::arity &f
            let mut row 0
            while lt row count:
                do:
                    let x parameter row
                    match run::evaluate &f x:
                        Result::Ok value: record_value value
                        Result::Err failure:
                            let trap_kind match failure.kind:
                                IrRuntimeErrorKind::DivisionByZero: 1
                                IrRuntimeErrorKind::Overflow: 2
                                _: 3
                            stopped trap_kind failure.index failure.span.file_id failure.span.start failure.span.end
                    set row add row 1
            ir::free f
            let mut j 0
            while lt j len &bytes:
                do:
                    capture unwrap byte_at &bytes j
                    set j add j 1
            free bytes
            arity
`;

type Report = [code: number, file: number, start: number, end: number];
let compiler: WebAssembly.Module | undefined;

function generate(index: number, file = 7) {
    compiler ??= compile(harness, files);
    const values: Array<number | null> = [];
    const traps = new Map<number, [number, number, number, number, number]>();
    const bytes: number[] = [];
    const instructions: Report[] = [];
    const errors: Report[] = [];
    const missing: Missing[] = [];
    const { main } = new WebAssembly.Instance(compiler, {
        test: {
            parameter(i: number) {
                assert.ok(i >= 0 && i < inputs.length);
                return inputs[i];
            },
            value(x: number) { values.push(x); },
            trap(...entry: [number, number, number, number, number]) {
                traps.set(values.length, entry);
                values.push(null);
            },
            byte(b: number) {
                assert.ok(b >= 0 && b <= 255);
                bytes.push(b);
            },
            op(...entry: Report) { instructions.push(entry); },
            missing(...entry: Missing) { missing.push(entry); },
            error(...entry: Report) { errors.push(entry); },
        },
    }).exports;
    assert.ok(typeof main === "function");
    const arity: number = main(index, inputs.length, file);
    return { arity, values, bytes, instructions, errors, missing, traps };
}

test("親の宣言による言語の選択と演算を、参照実行器と生成した Wasm で照合する", () => {
    for (const [index, [source, expected]] of valid.entries()) {
        const { arity, values, bytes, instructions, errors } = generate(index);
        assert.deepEqual(errors, [], source);
        assert.equal(arity, 1, source);
        assert.equal(values.length, inputs.length, source);
        const control = instructions.filter(([op]) => op >= 10);
        const starts = Array.from(source.matchAll(/ifzero/gu), m => Buffer.byteLength(source.slice(0, m.index)));
        assert.equal(control.length, starts.length * 3, source);
        for (const offset of starts) {
            assert.deepEqual(control.filter(([, , a]) => a === offset), [
                [10, 7, offset, offset + 6], [11, 7, offset, offset + 6], [12, 7, offset, offset + 6],
            ], source);
        }
        const mod = new WebAssembly.Module(Uint8Array.from(bytes));
        assert.deepEqual(WebAssembly.Module.imports(mod), []);
        const { main } = new WebAssembly.Instance(mod).exports;
        assert.ok(typeof main === "function");
        assert.equal(main.length, 1, source);
        for (const [i, x] of inputs.entries()) {
            const label = source + "  x = " + x;
            assert.equal(values[i], expected(x), label);
            assert.equal(main(x), values[i], label);
        }
        const spans = Array.from(source.matchAll(/\S+/gu), match => {
            const start = Buffer.byteLength(source.slice(0, match.index));
            return [start, start + Buffer.byteLength(match[0])];
        });
        for (const [, file, start, end] of instructions) {
            assert.equal(file, 7);
            assert.ok(spans.some(([a, b]) => a === start && b === end), source);
        }
        // 定数だけの式でも、内側の Byte 加算、色の合成、外側の Wide 加算を各語の位置に残す。
        if (source === "add 色 0 0 add 250 10 1") {
            const arithmetic = instructions.filter(([kind]) => kind >= 3);
            assert.deepEqual(arithmetic, [
                [3, 7, 12, 15], [6, 7, 12, 15],
                [5, 7, 4, 7], [3, 7, 4, 7], [5, 7, 4, 7], [3, 7, 4, 7],
                [3, 7, 0, 3],
            ]);
        }
    }
});

test("選択した枝の実行時エラーと最初に停止した命令の位置を照合する", () => {
    for (const [i, [source, expected, occurrence]] of faults.entries()) {
        const { values, bytes, instructions, errors, traps } = generate(valid.length + invalid.length + i, 49);
        assert.deepEqual(errors, [], source);
        assert.equal(values.length, inputs.length);
        const module = new WebAssembly.Module(Uint8Array.from(bytes));
        const { main } = new WebAssembly.Instance(module).exports;
        assert.ok(typeof main === "function");
        const locations = Array.from(source.matchAll(/div/gu), m => Buffer.byteLength(source.slice(0, m.index)));
        for (const [j, x] of inputs.entries()) {
            const answer = expected(x);
            const label = source + " x = " + x;
            if (typeof answer === "number") {
                assert.equal(values[j], answer, label);
                assert.equal(main(x), answer, label);
            } else {
                assert.equal(values[j], null, label);
                const [kind, pc, file, start, end] = traps.get(j)!;
                const offset = locations[occurrence(x)];
                assert.deepEqual([kind, file, start, end], [answer === "zero" ? 1 : 2, 49, offset, offset + 3], label);
                assert.deepEqual(instructions[pc], [7, 49, offset, offset + 3], label);
                assert.throws(() => main(x), WebAssembly.RuntimeError, label);
            }
        }
    }
});

test("入力の誤りに対応する種類と UTF-8 のバイト範囲を返し、命令を生成しない", () => {
    function check(index: number, file: number, error: Report, label: string, slot?: Missing) {
        const { arity, values, bytes, instructions, errors, missing } = generate(index, file);
        assert.deepEqual(missing, slot ? [slot] : [], label);
        assert.deepEqual(errors, [error], label);
        assert.equal(arity, -1);
        assert.deepEqual(instructions, []);
        assert.deepEqual(values, []);
        assert.deepEqual(bytes, []);
    }
    for (const [i, [source, reason, start, end, slot]] of invalid.entries()) {
        check(valid.length + i, 7, [reasons[reason], 7, start, end], source, slot);
    }
    check(0, -5, [reasons.invalidSpan, -5, 0, 0], "ファイル番号が負の場合");
});

const allocationHarness = String.raw`#entry main
#target core
#no_prelude
#import "../examples/compiler/mixed/frontend" as mixed
#import "../examples/compiler/mixed/frontend" as { MixedErrorKind }
#import "compiler/ir/verify" as ir
#import "compiler/ir/compose" as { ComposeErrorKind }
#import "compiler/ir/model" as { IrErrorKind }
#import "compiler/syntax/prefix" as { PrefixErrorKind }
#import "core/result" as *

fn storage %fn StdErrorKind fn i32 i32 \kind\stage:
    match kind:
        StdErrorKind::OutOfMemory: stage
        _: -1

fn error_code %fn MixedErrorKind i32 \kind:
    match kind:
        MixedErrorKind::Storage failure: storage failure 1
        MixedErrorKind::Prefix error:
            match error.kind:
                PrefixErrorKind::Storage failure: storage failure 2
                PrefixErrorKind::MissingChild _: 4
                PrefixErrorKind::ExtraInput: 5
                _: -2
        MixedErrorKind::Compose error:
            match error.kind:
                ComposeErrorKind::Storage failure: storage failure 3
                ComposeErrorKind::Verification failed:
                    match failed.kind:
                        IrErrorKind::Storage: 3
                        _: -3
                _: -3
        MixedErrorKind::ByteOutOfRange _: 6
        MixedErrorKind::UnknownToken _: 7
        _: -4

fn expression %fn i32 str \input:
    match input:
        0: "add 色 low add x 1 minus 1 2 add 250 10 byte minus 1 2"
        1: "add 色 1 2 3 byte minus 1"
        2: "色 1 2 3 x"
        3: "色 1 2 256"
        4: "色 1 2 wide x"
        _: "ifzero x ifzero 0 byte minus 1 2 div 1 0 色 1 2 3"

fn main %impure fn i32 i32 \input:
    match mixed::compile 3 expression input:
        Result::Ok function:
            ir::free function
            0
        Result::Err error: error_code error.kind
`;

test("途中の確保が失敗したときも、部分的な式、命令列、検証済みの関数を解放する", () => {
    const module = compile(allocationHarness, { ...files, ...allocatorFiles() });
    const stages = new Set<number>();
    for (const [input, expected] of [0, 4, 5, 6, 7, 0].entries()) {
        const baseline = observe(module, input);
        assert.equal(baseline.result, expected);
        assert.ok(baseline.requests.length > 0);
        assert.equal(baseline.frees, baseline.requests.length);
        assert.equal(baseline.live.size, 0);
        for (let at = 1; at <= baseline.requests.length; ++at) {
            const label = "入力 " + input + " の確保要求 " + at;
            const failure = observe(module, input, at);
            assert.ok(failure.result >= 1 && failure.result <= 3, label);
            assert.equal(failure.requests.length, at, label + " で変換を停止する");
            assert.equal(failure.frees, at - 1, label);
            assert.equal(failure.live.size, 0, label);
            stages.add(failure.result);
        }
    }
    assert.deepEqual(stages, new Set([1, 2, 3]), "言語固有の処理、構文解析、IR 合成の各段階で確保を検査する");
});

test("実装例と検査用の NEPL ソースの全体で丸括弧を使用しない", () => {
    const delimiters = String.fromCodePoint(40, 41, 0xff08, 0xff09, 0xfe59, 0xfe5a);
    for (const [file, source] of Object.entries({ ...example, harness, allocationHarness })) {
        for (const ch of delimiters) assert.ok(!source.includes(ch), file);
    }
});

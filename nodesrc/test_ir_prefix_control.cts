#!/usr/bin/env node
// 分岐の評価順、命令番号、参照先と入力中の UTF-8 位置を、テキストと NIR の往復で照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const { commonImports, buildProgram }: import("./ir_fixture.cts").IrFixture = require("./ir_fixture.cts");

// 参照実行器の仮想ファイルだけに記録処理を加え、同じ値を再計算する実装も検出する。
const files = compilerSources("alloc/io/endian/little", "core/hash/fnv1a32");
const interpreter = "/stdlib/compiler/ir/interpreter.nepl";
const fetchInstruction = "let instruction unwrap ir::get function i";
assert.equal(files[interpreter].split(fetchInstruction).length, 2);
files[interpreter] = files[interpreter]
    .replace("\nfn execute ", '\n#extern "control" "step" fn record_step %impure fn i32 unit\nfn execute ')
    .replace(fetchInstruction, "record_step i\n            " + fetchInstruction);

const harness = commonImports + String.raw`#import "compiler/ir/prefix" as p
#import "compiler/ir/prefix" as { PrefixIrError }
#import "compiler/backend/wasm" as wasm
#import "alloc/io/bytebuilder" as *
#extern "control" "read" fn read_byte %impure fn i32 i32
#extern "control" "write" fn write_byte %impure fn i32 impure fn i32 unit
#extern "control" "op" fn operation %impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "control" "span" fn position %impure fn i32 impure fn i32 impure fn i32 unit
#extern "control" "result" fn result %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit

${buildProgram("guarded", "direct")}
fn load %impure fn i32 impure fn i32 Result IrFunction PrefixIrError \mode\size:
    let mut out unwrap_ok byte_builder_with_capacity size
    let mut i 0
    while lt i size:
        do:
            set out unwrap_ok push out read_byte i
            set i add i 1
    let data unwrap_ok finish out
    if eq mode 0:
        then: p::parse IrSignature 1 37 unwrap_ok from_utf8 data
        else:
            let decoded p::decode &data
            free data
            decoded

fn send %impure fn i32 impure fn ByteBuf unit \channel\data:
    let mut i 0
    while lt i len &data:
        do:
            write_byte channel unwrap byte_at &data i
            set i add i 1
    free data

fn tag %fn IrBinaryOp i32 \kind:
    match kind:
        IrBinaryOp::Add: 2
        IrBinaryOp::Sub: 3
        IrBinaryOp::Mul: 4
        IrBinaryOp::DivS: 5
        IrBinaryOp::RemS: 6
        IrBinaryOp::Eq: 7
        IrBinaryOp::LtS: 8

fn inspect %impure fn &IrFunction impure fn i32 unit \f\argument:
    let mut i 0
    while lt i ir::len f:
        do:
            let row unwrap ir::get f i
            let s row.span
            position s.file_id s.start s.end
            match row.op:
                IrOp::Input n: operation 0 n 0 0
                IrOp::Const n: operation 1 n 0 0
                IrOp::Bool value:
                    let kind if value 15 14
                    operation kind 0 0 0
                IrOp::Binary b: operation tag b.kind b.left.index b.right.index 0
                IrOp::Select c: operation 9 c.condition.index c.when_true.index c.when_false.index
                IrOp::Return id: operation 10 id.index 0 0
                IrOp::If b: operation 11 b.condition.index b.otherwise b.merge
                IrOp::Else arm: operation 12 arm.when_true.index arm.merge 0
                IrOp::End id: operation 13 id.index 0 0
                _: operation -1 0 0 0
            set i add i 1
    send 0 unwrap_ok p::format f
    send 1 unwrap_ok p::encode f
    send 2 unwrap_ok wasm::emit f
    match interpreter::evaluate f argument:
        Result::Ok n: result 0 n 0 0 0 0
        Result::Err e:
            let kind match e.kind:
                IrRuntimeErrorKind::DivisionByZero: 1
                IrRuntimeErrorKind::Overflow: 2
                _: -1
            let s e.span
            result kind e.index 0 s.file_id s.start s.end

fn failure %impure fn i32 impure fn IrSpan unit \reason\s:
    result reason -1 -1 s.file_id s.start s.end

fn reject %impure fn PrefixIrError unit \error:
    match error:
        PrefixIrError::UnknownToken s: failure 3 s
        PrefixIrError::Unexpected s: failure 4 s
        PrefixIrError::Truncated s: failure 5 s
        PrefixIrError::InvalidReference s: failure 6 s
        PrefixIrError::InvalidBinding s: failure 7 s
        PrefixIrError::Malformed n: result 8 n -1 0 0 0
        PrefixIrError::Checksum: result 9 -1 -1 0 0 0
        PrefixIrError::Verification e:
            let s e.span
            match e.kind:
                IrErrorKind::ExpectedI32 id: result 10 e.index id.index s.file_id s.start s.end
                IrErrorKind::ExpectedBool id: result 11 e.index id.index s.file_id s.start s.end
                IrErrorKind::OutOfScope scope: result 12 e.index scope.value.index s.file_id s.start s.end
                IrErrorKind::InvalidInput n: result 13 e.index n s.file_id s.start s.end
                _: failure -2 s
        _: failure -3 IrSpan 0 0 0

fn main %impure fn i32 impure fn i32 impure fn i32 i32 \mode\size\argument:
    let function %Result IrFunction PrefixIrError if eq mode 2:
        then: Result::Ok direct 0
        else: load mode size
    match function:
        Result::Err error: reject error
        Result::Ok f:
            inspect &f argument
            ir::free f
    0
`;
assert.doesNotMatch(harness, /[()（）﹙﹚]/u);

type Span = [file: number, start: number, end: number];
type Op = [kind: number, a: number, b: number, c: number];
type Outcome = [code: number, value: number, operand: number, ...Span];
type Expected = number | [reason: 1 | 2, index: number];
let compiled: WebAssembly.Module | undefined;

// 文字列は前置形式、バイト列は NIR、引数なしでは既存の命令列を直接使用する。
function run(input: string | Buffer | undefined, argument: number) {
    compiled ??= compile(harness, files);
    const bytes = Buffer.isBuffer(input) ? input : Buffer.from(input ?? "");
    const streams: number[][] = [[], [], []];
    const ops: Op[] = [], spans: Span[] = [], steps: number[] = [], results: Outcome[] = [];
    const { main } = new WebAssembly.Instance(compiled, {
        control: {
            read(i: number) { assert.ok(i >= 0 && i < bytes.length); return bytes[i]; },
            write(k: number, b: number) { assert.ok(b >= 0 && b <= 255); streams[k].push(b); },
            op(...op: Op) { assert.ok(op[0] >= 0); ops.push(op); },
            span(...span: Span) { spans.push(span); },
            step(i: number) { steps.push(i); },
            result(...result: Outcome) { results.push(result); },
        },
    }).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(input === undefined ? 2 : Buffer.isBuffer(input) ? 1 : 0, bytes.length, argument), 0);
    assert.equal(results.length, 1);
    assert.equal(ops.length, spans.length);
    return {
        ops, spans, steps, result: results[0], text: Buffer.from(streams[0]).toString("utf8"),
        binary: Buffer.from(streams[1]), wasm: Buffer.from(streams[2]),
    };
}

type Trace = ReturnType<typeof run>;

function checkWire(trace: Trace) {
    const { binary, ops, spans } = trace;
    const version = ops.some(([op]) => op >= 14) ? 6 : ops.some(([op]) => op === 11) ? 5 : 4;
    assert.deepEqual(binary.subarray(0, 4), Buffer.of(78, 73, 82, version));
    const limit = binary.length - 4 - 12 * ops.length;
    let cursor = 16, position = limit;
    if (version === 6) {
        assert.equal(binary.readInt32LE(4), binary.length - 24);
        assert.equal(binary.readInt32LE(8), 0);
        assert.equal(binary.readInt32LE(12), 1);
        assert.equal(binary.readInt32LE(16), 1);
        assert.deepEqual(binary.subarray(20, 27), Buffer.of(0, 1, 0, 0, 0, 0, 0));
        assert.deepEqual(binary.subarray(27, 43), Buffer.alloc(16));
        assert.equal(binary.readInt32LE(43), ops.length);
        cursor = 51;
        assert.equal(binary.readInt32LE(47), limit - cursor);
    } else {
        assert.equal(binary.readInt32LE(4), ops.length);
        assert.equal(binary.readInt32LE(8), binary.length - 20);
        assert.equal(binary.readInt32LE(12), 1);
    }
    const controls: number[][] = [];
    while (cursor < limit) {
        const tag = binary[cursor++];
        if (tag === 1 || tag === 23 || tag === 24) cursor += 4;
        if (tag === 23 || tag === 24) continue;
        if (tag === 25 || tag === 26 || tag === 29 || tag === 30) {
            const ints = [0, 4, 8].map(i => binary.readInt32LE(position + i));
            controls.push([tag, ...ints]);
        } else {
            assert.ok(tag <= 13, "未知の命令タグ " + tag);
        }
        position += 12;
    }
    assert.equal(cursor, limit);
    assert.equal(position, binary.length - 4);
    const expected = ops.flatMap(([kind], i) => {
        if (kind < 11) return [];
        const tag = [25, 26, 26, 29, 30][kind - 11];
        return [[tag, ...spans[i]]];
    });
    assert.deepEqual(controls, expected, trace.text);
}

function checkText(trace: Trace, source: string) {
    const bytes = Buffer.from(source);
    const names = ["arg", "i32", "add", "sub", "mul", "div_s", "rem_s", "eq", "lt_s", "select",
        "return", "if", "yield", "yield", "false", "true"];
    for (const [i, [kind, n]] of trace.ops.entries()) {
        const [file, start, end] = trace.spans[i];
        assert.ok(file === 37 && 0 <= start && start < end && end <= bytes.length, source);
        const token = names[kind] + (kind < 2 ? " " + n : "");
        assert.equal(bytes.subarray(start, end).toString("utf8"), token, source);
    }
}

// テキストを再解析すると位置は正規形の入力を指す。NIR は元の位置をそのまま保つ。
function roundTrip(input: string | undefined, argument: number, expected: Expected, path?: number[]) {
    const original = run(input, argument);
    const label = input ?? "直接構築した分岐";
    assert.ok(original.text.length > 0, label + " " + JSON.stringify(original.result));
    assert.match(original.text, /^(?:let|return) [a-z0-9_-]+(?: [a-z0-9_-]+)*$/, label);
    if (input !== undefined) checkText(original, input);
    const parsed = run(original.text, argument);
    checkText(parsed, original.text);
    assert.equal(parsed.text, original.text, label);
    assert.deepEqual(parsed.ops, original.ops, label);
    assert.deepEqual(parsed.steps, original.steps, label);
    if (path) assert.deepEqual(original.steps, path, label);
    for (const trace of [original, parsed]) {
        checkWire(trace);
        assert.deepEqual(run(trace.binary, argument), trace, label);
        const module = new WebAssembly.Module(Uint8Array.from(trace.wasm));
        assert.deepEqual(WebAssembly.Module.imports(module), []);
        const { main } = new WebAssembly.Instance(module).exports;
        assert.ok(typeof main === "function");
        if (typeof expected === "number") {
            assert.deepEqual(trace.result, [0, expected, 0, 0, 0, 0], label);
            assert.equal(main(argument), expected, label);
        } else {
            const [reason, index] = expected;
            assert.deepEqual(trace.result, [reason, index, 0, ...trace.spans[index]], label);
            assert.equal(trace.steps.at(-1), index, label);
            assert.throws(() => main(argument), WebAssembly.RuntimeError, label);
        }
    }
    return original;
}

const guarded = "return if eq arg 0 i32 0 yield i32 42 yield div_s i32 1 arg 0";

test("if は条件を一度だけ評価し、選択しなかった側の除算を実行しない", () => {
    const trace = roundTrip(guarded, 0, 42, [0, 1, 2, 3, 4, 5, 10]);
    assert.deepEqual(trace.ops, [
        [0, 0, 0, 0], [1, 0, 0, 0], [7, 0, 1, 0], [11, 2, 5, 9], [1, 42, 0, 0],
        [12, 4, 9, 0], [1, 1, 0, 0], [0, 0, 0, 0], [5, 6, 7, 0], [13, 8, 0, 0], [10, 9, 0, 0],
    ]);
    assert.equal(trace.spans[5][1], guarded.indexOf("yield"));
    assert.equal(trace.spans[9][1], guarded.lastIndexOf("yield"));
    roundTrip(guarded, -1, -1, [0, 1, 2, 3, 6, 7, 8, 9, 10]);
    const eager = "return select eq arg 0 i32 0 i32 42 div_s i32 1 arg 0";
    roundTrip(eager, 0, [1, 6], [0, 1, 2, 3, 4, 5, 6]);
    const condition = "return if eq div_s i32 7 arg 0 i32 1 yield i32 42 yield div_s i32 1 i32 0";
    roundTrip(condition, 7, 42, [0, 1, 2, 3, 4, 5, 6, 7, 12]);
    roundTrip(condition, 0, [1, 2], [0, 1, 2]);
    roundTrip(condition, 3, [1, 10], [0, 1, 2, 3, 4, 5, 8, 9, 10]);
});

test("外側の値を参照する空の枝、枝内の束縛、入れ子、合流後の値の再利用を保つ", () => {
    const empty = "let 0 arg 0 return if eq ref 0 i32 0 yield ref 0 yield ref 0";
    roundTrip(empty, 0, 0, [0, 1, 2, 3, 4, 6]);
    roundTrip(empty, -4, -4, [0, 1, 2, 3, 5, 6]);
    const nested = "let 0 arg 0 return if lt_s ref 0 i32 0 let 4 i32 2 " +
        "yield if eq ref 0 i32 -7 yield add ref 4 i32 40 yield ref 4 yield ref 0";
    roundTrip(nested, -7, 42, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 14]);
    roundTrip(nested, -8, 2, [0, 1, 2, 3, 4, 5, 6, 7, 11, 12, 14]);
    roundTrip(nested, 9, 9, [0, 1, 2, 3, 13, 14]);
    const merged = "let 7 if eq arg 0 i32 0 yield i32 2 yield i32 3 return add ref 7 ref 7";
    roundTrip(merged, 0, 4, [0, 1, 2, 3, 4, 5, 8, 9]);
    roundTrip(merged, 8, 6, [0, 1, 2, 3, 6, 7, 8, 9]);
    const unused = "return if eq arg 0 i32 0 let 6 div_s i32 1 arg 0 yield i32 42 yield i32 2";
    roundTrip(unused, 0, [1, 6]);
    roundTrip(unused, 1, 2);
    const overflow = "return if lt_s arg 0 i32 0 yield div_s i32 -2147483648 i32 -1 yield i32 1";
    roundTrip(overflow, -1, [2, 6]);
    roundTrip(overflow, 0, 1);
    const direct = roundTrip(undefined, 4, 21);
    assert.deepEqual([3, 5, 8].map(i => direct.spans[i]), [[3, 3, 4], [3, 5, 6], [3, 8, 9]]);
});

function rejected(input: string | Buffer) {
    const trace = run(input, 0);
    assert.deepEqual(trace.ops, []);
    assert.deepEqual(trace.steps, []);
    assert.equal(trace.wasm.length + trace.binary.length + trace.text.length, 0);
    return trace.result;
}

test("未選択の枝も検証し、型、構文、参照範囲の違反を元の語で診断する", () => {
    const yes = "return if eq i32 0 i32 0 ";
    const no = "return if eq i32 0 i32 1 ";
    const cases: [text: string, reason: number, token: string, at?: number, id?: number, first?: boolean][] = [
        ["return if arg 0 yield i32 2 yield i32 3", 11, "if", 1, 0],
        [yes + "yield i32 42 yield eq i32 0 i32 1", 10, "yield", 9, 8],
        [no + "yield eq i32 0 i32 1 yield i32 42", 10, "yield", 7, 6, true],
        [yes + "yield i32 42 yield arg 1", 13, "arg 1", 6, 1],
        [yes + "yield i32 42 yield 未定義", 3, "未定義"],
        [yes + "yield i32 42 return i32 3", 4, "return"],
        [no + "i32 42 yield i32 3", 4, "i32 42"],
        [yes + "yield i32 42", 5, ""],
        [yes + "yield i32 42 yield", 5, ""],
        ["return yield i32 2", 4, "yield"],
        [yes + "yield i32 42 yield ref 4", 6, "ref 4"],
        [yes + "yield i32 42 let 7 i32 8 yield ref 7", 7, "let 7"],
        [yes + "let 4 i32 2 yield ref 4 yield ref 4", 12, "yield", 6, 4],
        ["let 7 if eq arg 0 i32 0 let 4 i32 2 yield ref 4 yield i32 3 return ref 4", 12, "return", 8, 4],
        ["let 7 if eq arg 0 i32 0 yield i32 2 let 6 i32 3 yield ref 6 return ref 6", 12, "return", 8, 6],
    ];
    for (const [text, reason, token, at = -1, id = -1, first = false] of cases) {
        const index = first ? text.indexOf(token) : text.lastIndexOf(token);
        assert.ok(index >= 0);
        const start = Buffer.byteLength(text.slice(0, index));
        assert.deepEqual(rejected(text), [reason, at, id, 37, start, start + Buffer.byteLength(token)], text);
    }
});

// 元の言語に由来する位置は前置テキストの語長から再計算できない。
// 即値を伴わない if と yield の直後に、子の先頭タグを配置する。
function compact(code: number[], positions: Span[], version = 5) {
    const bodySize = code.length + positions.length * 12;
    const bytes = Buffer.alloc(20 + bodySize);
    bytes.set([78, 73, 82, version]);
    bytes.writeInt32LE(positions.length, 4);
    bytes.writeInt32LE(bodySize, 8);
    bytes.writeInt32LE(1, 12);
    bytes.set(code, 16);
    positions.flat().forEach((n, i) => bytes.writeInt32LE(n, 16 + code.length + 4 * i));
    return seal(bytes);
}

function seal(bytes: Buffer) {
    let hash = 0x811c9dc5;
    for (const byte of bytes.subarray(0, -4)) hash = Math.imul(hash ^ byte, 16777619);
    bytes.writeInt32LE(hash, bytes.length - 4);
    return bytes;
}

test("第 5 版で if と二つの yield を即値なしで読み、元の言語の UTF-8 位置を保持する", () => {
    const code = [10, 25, 7, 0, 1, 0, 0, 0, 0, 26, 1, 42, 0, 0, 0, 26, 5, 1, 1, 0, 0, 0, 0];
    const words = ["返す", "もし", "等しい", "引数", "零", "真なら", "四十二", "偽なら", "除算", "一", "引数"];
    let offset = 0;
    const positions = words.map((word): Span => {
        const start = offset;
        offset += Buffer.byteLength(word);
        return [83, start, offset];
    });
    const bytes = compact(code, positions);
    const parsed = run(guarded, 0);
    const trace = run(bytes, 0);
    assert.deepEqual(trace.ops, parsed.ops);
    assert.deepEqual(trace.result, [0, 42, 0, 0, 0, 0]);
    assert.deepEqual(trace.spans, [3, 4, 2, 1, 6, 5, 9, 10, 8, 7, 0].map(i => positions[i]));
    checkWire(trace);
    assert.deepEqual(run(trace.binary, 0), trace);
    assert.equal(rejected(compact(code, positions, 4))[0], 8);
    for (const [at, tag] of [[1, 26], [9, 25], [15, 10]]) {
        const wrong = code.slice();
        wrong[at] = tag;
        const [reason] = rejected(compact(wrong, positions));
        assert.ok([4, 5, 8].includes(reason), "分岐の構文を拒否する " + reason);
    }
    const damaged = Buffer.from(bytes);
    damaged[27] ^= 1;
    assert.equal(rejected(damaged)[0], 9);
});

test("真偽値の一命令を第 6 版で保存し、型と参照位置と選択した枝を保つ", () => {
    const yes = roundTrip("return if true yield i32 42 yield div_s i32 1 i32 0", 0, 42);
    const no = roundTrip("return if false yield div_s i32 1 i32 0 yield arg 0", 42, 42);
    assert.deepEqual(yes.ops[0], [15, 0, 0, 0]);
    assert.deepEqual(no.ops[0], [14, 0, 0, 0]);
    roundTrip("return select true arg 0 i32 7", 42, 42);
    roundTrip("let 0 false return select ref 0 i32 7 arg 0", -9, -9);
    roundTrip("return select false div_s i32 1 i32 0 i32 42", 0, [1, 3]);
    assert.equal(rejected("return true")[0], 10);
    assert.equal(rejected("return add false i32 1")[0], 10);
    assert.equal(rejected("return if true yield i32 42 yield false")[0], 10);
    assert.equal(rejected("return select 1 arg 0 i32 42")[0], 3);
    assert.equal(rejected("return select i32 1 arg 0 i32 42")[0], 11);
});

test("第 6 版の select で最初に型が合わない子と演算の位置をテキストと照合する", () => {
    // false と arg 0 はどちらも 5 バイトの語で、NIR では 1 バイトのタグになる。
    const { binary } = run("return select false arg 0 arg 0", 3);
    assert.deepEqual(binary.subarray(51, 56), Buffer.of(10, 9, 29, 0, 0));
    for (const [children, reason, operand] of [
        [[0, 29, 29], 11, 0],
        [[29, 29, 29], 10, 1],
        [[29, 0, 29], 10, 2],
    ] as const) {
        const text = "return select " + children.map(tag => tag === 29 ? "false" : "arg 0").join(" ");
        const changed = Buffer.from(binary);
        changed.set(children, 53);
        const expected = [reason, 3, operand, 37, 7, 13];
        assert.deepEqual(rejected(text), expected, text);
        assert.deepEqual(rejected(seal(changed)), expected, text);
    }
});

test("旧版への真偽値タグの混入と、単一関数で表せない署名・宣言を拒否する", () => {
    const trace = run("return if true yield arg 0 yield i32 7", 3);
    const bytes = trace.binary;
    assert.equal(bytes[3], 6);
    const code = Array.from(bytes.subarray(51, 51 + bytes.readInt32LE(47)));
    assert.equal(rejected(compact(code, trace.spans, 5))[0], 8);
    const direct = run("return select false arg 0 i32 7", 3);
    const plain = direct.binary;
    const expression = Array.from(plain.subarray(51, 51 + plain.readInt32LE(47)));
    assert.equal(rejected(compact(expression, direct.spans, 4))[0], 8);
    for (const offset of [8, 20, 25, 26, 27, 31, 35, 39]) {
        const wrong = Buffer.from(bytes);
        wrong[offset] = 1;
        assert.equal(rejected(seal(wrong))[0], 8, "offset " + offset);
    }
    const bad = Buffer.from(bytes);
    bad[bad.length - 1] ^= 1;
    assert.equal(rejected(bad)[0], 9);
});

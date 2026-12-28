#!/usr/bin/env node
// 検証済みの同一の IR を簡約前後で参照実行し、両方から生成した Wasm と照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const { commonImports }: import("./ir_fixture.cts").IrFixture = require("./ir_fixture.cts");

type Outcome = number | "zero" | "overflow";
type Case = { name: string; source: string; binaries: number; flags: string; rows: [number, Outcome][] };
const lo = -2147483648, hi = 2147483647;
const cases: Case[] = [
    {
        name: "同じ仮引数の上限と偽の側の下限",
        source: "return if lt_s arg 0 i32 5 yield select lt_s arg 0 i32 8 i32 11 i32 12 " +
            "yield select lt_s arg 0 i32 5 i32 13 i32 14",
        binaries: 1, flags: "10", rows: [[lo, 11], [4, 11], [5, 14], [hi, 14]],
    },
    {
        name: "比較方向の反転と不一致の証明",
        source: "return if lt_s arg 0 i32 5 yield select eq i32 5 arg 0 i32 11 i32 12 " +
            "yield select lt_s i32 4 arg 0 i32 13 i32 14",
        binaries: 1, flags: "01", rows: [[4, 12], [5, 13], [hi, 13]],
    },
    {
        name: "等号と両向きの比較",
        source: "return if eq arg 0 i32 42 yield select lt_s i32 41 arg 0 i32 1 i32 2 " +
            "yield select eq i32 42 arg 0 i32 3 i32 4",
        binaries: 1, flags: "10", rows: [[41, 4], [42, 1], [43, 4]],
    },
    {
        name: "同じ計算結果の再参照",
        source: "let 2 add arg 0 i32 1 return select eq ref 2 ref 2 sub ref 2 ref 2 i32 9",
        binaries: 1, flags: "1", rows: [[lo, 0], [0, 0], [hi, 0]],
    },
    {
        name: "i32 の上下端",
        source: "return add select lt_s arg 0 i32 -2147483648 i32 1 i32 2 " +
            "select lt_s i32 2147483647 arg 0 i32 4 i32 8",
        binaries: 0, flags: "00", rows: [[lo, 10], [hi, 10]],
    },
    {
        name: "厳密な不等式を証明できない区間",
        source: "return if lt_s arg 0 i32 5 yield select lt_s arg 0 i32 4 i32 1 i32 2 " +
            "yield select lt_s i32 5 arg 0 i32 3 i32 4",
        binaries: 3, flags: "", rows: [[3, 1], [4, 2], [5, 4], [6, 3]],
    },
    {
        name: "加減算による符号付き整数の折り返し",
        source: "return if lt_s arg 0 i32 0 yield select lt_s sub arg 0 i32 1 i32 0 i32 1 i32 2 " +
            "yield select lt_s add arg 0 i32 1 i32 0 i32 3 i32 4",
        binaries: 5, flags: "", rows: [[lo, 2], [-1, 1], [0, 4], [hi, 3]],
    },
    {
        name: "合流後の制約の失効",
        source: "let 7 if lt_s arg 0 i32 0 yield i32 2 yield i32 3 " +
            "return select lt_s arg 0 i32 0 ref 7 i32 4",
        binaries: 2, flags: "", rows: [[-1, 2], [0, 4]],
    },
    {
        name: "入れ子の内側と外側の境界",
        source: "return if lt_s arg 0 i32 5 yield if lt_s arg 0 i32 2 " +
            "yield select lt_s arg 0 i32 2 i32 1 i32 2 yield select lt_s arg 0 i32 2 i32 3 i32 4 " +
            "yield select lt_s arg 0 i32 5 i32 5 i32 6",
        binaries: 2, flags: "100", rows: [[1, 1], [2, 4], [5, 6]],
    },
    {
        name: "乗算と加算の下位 32 ビット",
        source: "return add mul i32 2147483647 i32 2 i32 3",
        binaries: 0, flags: "", rows: [[0, 1]],
    },
    {
        name: "最小値の剰余",
        source: "return rem_s i32 -2147483648 i32 -1",
        binaries: 0, flags: "", rows: [[0, 0]],
    },
    {
        name: "選択した節だけで生じる商のオーバーフロー",
        source: "return if lt_s arg 0 i32 0 yield div_s i32 -2147483648 i32 -1 yield i32 1",
        binaries: 2, flags: "", rows: [[-1, "overflow"], [0, 1]],
    },
    {
        name: "先行評価する選択式のゼロ除算",
        source: "return select eq i32 5 i32 5 i32 9 div_s i32 3 i32 0",
        binaries: 1, flags: "1", rows: [[0, "zero"]],
    },
];

const one = "IrOp::Const 1", two = "IrOp::Const 2", five = "IrOp::Const 5";
const add = "IrOp::Binary IrBinary IrBinaryOp::Add IrValueId 0 IrValueId 1";
const ret = (i: number) => "IrOp::Return IrValueId " + i;
const call = "IrOp::Call IrCall IrCallee::Direct IrFunctionId 0 IrSignatureId 0 IrRange 0 0";
const modules = [
    { name: "別の関数に属する絶対位置と相対位置", first: 2, start: 2, ops: [five, ret(0), one, two, add, ret(2)],
        binaries: 0, calls: 0, expected: 3 },
    // 共有する Add は定義 0 からなら 5 + 1、定義 1 からなら 1 + 2 である。
    { name: "複数の定義に共有された命令範囲", first: 5, start: 1, ops: [five, one, two, add, ret(2)],
        binaries: 1, calls: 0, expected: 3 },
    { name: "呼び出しごとに異なる値の定義", first: 2, start: 2,
        ops: [five, ret(0), call, call, "IrOp::Binary IrBinary IrBinaryOp::Eq IrValueId 0 IrValueId 1", one, two,
            "IrOp::Select IrChoice IrValueId 2 IrValueId 3 IrValueId 4", ret(5)],
        binaries: 1, calls: 2, expected: 1 },
];

function moduleSource({ first, start, ops }: typeof modules[number], i: number) {
    const emit = ops.map((op, j) =>
        `    let code unwrap_ok v::push code IrInstruction ${op} IrSpan 7 ${j} ${j + 1}`);
    return String.raw`fn graph_${i} %impure fn void IrModule \void:
    let params %Vec IrType v::empty
    let arguments %Vec IrValueId v::empty
    let types %Vec IrFunctionType v::empty
    let types unwrap_ok v::push types IrFunctionType IrRange 0 0 IrType::I32 true
    let defs %Vec IrDefinition v::empty
    let defs unwrap_ok v::push defs IrDefinition IrSignatureId 0 IrRange 0 ${first} IrSpan 7 0 ${first}
    let defs unwrap_ok v::push defs IrDefinition IrSignatureId 0 IrRange ${start} ${ops.length - start} IrSpan 7 ${start} ${ops.length}
    let code %Vec IrInstruction v::empty
${emit.join("\n")}
    unwrap_ok m::verify params types defs code arguments IrFunctionId 1
`;
}

const harness = commonImports + String.raw`#import "compiler/ir/prefix" as p
#import "compiler/ir/module" as m
#import "compiler/ir/module" as { IrModule }
#import "compiler/backend/wasm" as wasm
#extern "test" "row" fn row %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "byte" fn send %impure fn i32 impure fn i32 unit
#extern "test" "outcome" fn report %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit

${modules.map(moduleSource).join("\n")}
fn inspect %impure fn i32 impure fn IrInstruction unit \phase\item:
    let kind match item.op:
        IrOp::Binary _: 1
        IrOp::Bool b: if b 2 3
        IrOp::Call _: 4
        IrOp::Select _: 5
        _: 0
    let at item.span
    row phase kind at.file_id at.start at.end

fn bytes %impure fn i32 impure fn ByteBuf unit \phase\code:
    let mut i 0
    while lt i len &code:
        do:
            send phase unwrap byte_at &code i
            set i add i 1
    free code

fn observe %impure fn i32 impure fn &IrFunction impure fn i32 unit \phase\f\x:
    let mut i 0
    while lt i ir::len f:
        do:
            inspect phase unwrap ir::get f i
            set i add i 1
    bytes phase unwrap_ok wasm::emit f
    match interpreter::evaluate f x:
        Result::Ok n: report phase 0 n 0 0
        Result::Err e:
            let kind match e.kind:
                IrRuntimeErrorKind::DivisionByZero: 1
                IrRuntimeErrorKind::Overflow: 2
                _: -1
            let at e.span
            report phase kind e.index at.start at.end

fn observe %impure fn i32 impure fn &IrModule unit \phase\program:
    let mut i 0
    while lt i m::instruction_count program:
        do:
            inspect phase unwrap m::instruction program i
            set i add i 1
    bytes phase unwrap_ok wasm::emit program

fn main %impure fn i32 impure fn i32 i32 \which\x:
    if lt which 0:
        then:
            let original match sub 0 which:
${modules.map((_, i) => `                ${i + 1}: graph_${i}`).join("\n")}
                _:
                    #intrinsic "unreachable"
            observe 0 &original
            let optimized m::simplify original
            observe 1 &optimized
            m::free optimized
        else:
            let source match which:
${cases.map((c, i) => `                ${i}: ${JSON.stringify(c.source)}`).join("\n")}
                _:
                    #intrinsic "unreachable"
            let original unwrap_ok p::parse IrSignature 1 7 source
            observe 0 &original x
            let optimized ir::simplify original
            observe 1 &optimized x
            ir::free optimized
    0
`;
assert.doesNotMatch(harness, /[()（）]/u);

type Snapshot = { kinds: number[]; spans: number[][]; code: number[]; outcome: number[] };
let compiled: WebAssembly.Module | undefined;
function inspect(which: number, input: number) {
    compiled ??= compile(harness, compilerSources("alloc/io/endian/little", "core/hash/fnv1a32"));
    const states: Snapshot[] = Array.from({ length: 2 }, () => ({ kinds: [], spans: [], code: [], outcome: [] }));
    const { main } = new WebAssembly.Instance(compiled, { test: {
        row(i: number, kind: number, ...span: number[]) {
            states[i].kinds.push(kind);
            states[i].spans.push(span);
        },
        byte(i: number, b: number) { states[i].code.push(b); },
        outcome(i: number, ...values: number[]) { states[i].outcome.push(...values); },
    } }).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(which, input), 0);
    assert.deepEqual(states[1].spans, states[0].spans);
    assert.deepEqual(states[1].outcome, states[0].outcome);
    return states;
}

function check(snapshot: Snapshot, expected: Outcome, args: number[]) {
    const module = new WebAssembly.Module(Uint8Array.from(snapshot.code));
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const { main } = new WebAssembly.Instance(module).exports;
    assert.ok(typeof main === "function");
    assert.equal(main.length, args.length);
    if (typeof expected === "number") assert.equal(main(...args), expected);
    else assert.throws(() => main(...args), WebAssembly.RuntimeError);
}

for (const [index, sample] of cases.entries()) {
    test(sample.name, () => {
        for (const [input, expected] of sample.rows) {
            const states = inspect(index, input);
            const { kinds, outcome, spans } = states[1];
            assert.equal(kinds.filter(k => k === 1).length, sample.binaries);
            assert.equal(kinds.filter(k => k === 2 || k === 3).map(k => k === 2 ? 1 : 0).join(""), sample.flags);
            if (sample.flags.length) assert.ok(!kinds.includes(5));
            if (typeof expected === "number") assert.deepEqual(outcome, [0, expected, 0, 0]);
            else {
                assert.equal(outcome[0], expected === "zero" ? 1 : 2);
                assert.deepEqual(spans[outcome[1]], [7, outcome[2], outcome[3]]);
                assert.equal(sample.source.slice(outcome[2], outcome[3]), "div_s");
            }
            for (const state of states) check(state, expected, [input]);
        }
    });
}

for (const [index, fixture] of modules.entries()) {
    test(fixture.name, () => {
        const states = inspect(-1 - index, 0);
        assert.equal(states[1].kinds.filter(k => k === 1).length, fixture.binaries);
        assert.equal(states[1].kinds.filter(k => k === 4).length, fixture.calls);
        for (const state of states) check(state, fixture.expected, []);
    });
}

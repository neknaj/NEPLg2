// 検証済みの同じ IR から命令を生成し、参照実行器の戻り値と停止理由を同じ入力で調べる。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

const commonImports = String.raw`#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/ir/interpreter" as interpreter
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
`;

const input = "IrOp::Input 0";
const constant = "IrOp::Const literal";
const binary = (name: string, a: number, b: number) =>
    `IrOp::Binary IrBinary IrBinaryOp::${name} IrValueId ${a} IrValueId ${b}`;
const select = (condition: number, yes: number, no: number) =>
    `IrOp::Select IrChoice IrValueId ${condition} IrValueId ${yes} IrValueId ${no}`;
const branch = (condition: number, otherwise: number, merge: number) =>
    `IrOp::If IrBranch IrValueId ${condition} ${otherwise} ${merge}`;
const alternative = (value: number, merge: number) => `IrOp::Else IrElse IrValueId ${value} ${merge}`;
const end = (value: number) => `IrOp::End IrValueId ${value}`;
const returned = (index: number) => `IrOp::Return IrValueId ${index}`;
const arithmetic = (name: string) => [input, constant, binary(name, 0, 1), returned(2)];
const compare = (name: string) => [input, constant, binary(name, 0, 1), select(2, 0, 1), returned(3)];

const programs = {
    identity: [input, returned(0)],
    constant: [constant, returned(0)],
    add: arithmetic("Add"),
    sub: arithmetic("Sub"),
    mul: arithmetic("Mul"),
    div: arithmetic("DivS"),
    rem: arithmetic("RemS"),
    eq: [input, constant, binary("Eq", 0, 1), "IrOp::Const 1", "IrOp::Const 0", select(2, 3, 4), returned(5)],
    min: compare("LtS"),
    repeat: [input, constant, binary("Mul", 0, 1), input, binary("Sub", 2, 3), returned(4)],
    eager: [input, constant, binary("DivS", 0, 1), binary("Eq", 0, 0), select(3, 0, 2), returned(4)],
    transform: [input, "IrOp::Const 3", binary("Mul", 0, 1), "IrOp::Const 1", binary("Add", 2, 3), returned(4)],
    guarded: [input, "IrOp::Const 0", binary("Eq", 0, 1), branch(2, 5, 8),
              "IrOp::Const 42", alternative(4, 8), "IrOp::Const 84", binary("DivS", 6, 0), end(7), returned(8)],
    nested: [input, "IrOp::Const 0", binary("LtS", 0, 1), branch(2, 11, 13),
             constant, binary("Eq", 0, 4), branch(5, 8, 10),
             "IrOp::Const 42", alternative(7, 10), "IrOp::Const 24", end(9),
             alternative(10, 13), input, end(12), returned(13)],
    trapped: [input, "IrOp::Const 0", binary("LtS", 0, 1), branch(2, 7, 11),
              "IrOp::Const -2147483648", "IrOp::Const -1", binary("DivS", 4, 5), alternative(6, 11),
              "IrOp::Const 84", "IrOp::Const 0", binary("DivS", 8, 9), end(10), returned(11)],
};
export type Program = keyof typeof programs | "longArm" | "slots" | "wide" | "chain";
const programNames = Object.keys(programs) as (keyof typeof programs)[];
const names: Program[] = [...programNames, "longArm", "slots", "wide", "chain"];

function buildProgram(name: keyof typeof programs, identifier: string = name) {
    const ops = programs[name];
    const lines = ops.map((op, i) =>
        `    let code unwrap_ok v::push code IrInstruction ${op} IrSpan 3 ${i} ${i + 1}`);
    return String.raw`fn ${identifier} %impure fn i32 IrFunction \literal:
    let code %Vec IrInstruction unwrap_ok v::with_capacity ${ops.length}
${lines.join("\n")}
    unwrap_ok ir::verify code
`;
}

function buildCases() {
    return programNames.map((name, i) => buildProgram(name, `sample_${i}`)).join("\n");
}

const support = String.raw`#extern "test" "capture" fn capture %impure fn i32 unit
#extern "test" "stack" fn stack %impure fn i32 unit
#extern "test" "zero" fn stopped_zero %impure fn i32 i32
#extern "test" "overflow" fn stopped_overflow %impure fn i32 i32

${buildCases()}
fn large %impure fn i32 impure fn i32 impure fn bool IrFunction \literal\count\wide:
    let mut code %Vec IrInstruction unwrap_ok v::with_capacity add count 4
    let mut i 0
    while lt i count:
        do:
            let at IrSpan 13 i add i 1
            let value if wide literal if eq i 0 literal add literal 1
            set code unwrap_ok v::push code IrInstruction IrOp::Const value at
            set i add i 1
    let at IrSpan 13 count count
    let last IrValueId sub count 1
    if wide:
        then:
            let arg IrValueId count
            let pair IrBinary IrBinaryOp::LtS arg IrValueId 0
            let choice IrChoice IrValueId add count 1 arg last
            set code unwrap_ok v::push code IrInstruction IrOp::Input 0 at
            set code unwrap_ok v::push code IrInstruction IrOp::Binary pair at
            set code unwrap_ok v::push code IrInstruction IrOp::Select choice at
            set code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId add count 2 at
        else:
            set code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 0 at
    unwrap_ok ir::verify code

fn chain %impure fn i32 impure fn i32 IrFunction \literal\count:
    let mut code %Vec IrInstruction unwrap_ok v::with_capacity add count 1
    set code unwrap_ok v::push code IrInstruction IrOp::Input 0 IrSpan 2 0 1
    set code unwrap_ok v::push code IrInstruction IrOp::Const literal IrSpan 2 1 2
    let mut i 2
    while lt i count:
        do:
            let pair IrBinary IrBinaryOp::Add IrValueId sub i 1 IrValueId sub i 2
            set code unwrap_ok v::push code IrInstruction IrOp::Binary pair IrSpan 2 i add i 1
            set i add i 1
    set code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId sub i 1 IrSpan 2 i i
    unwrap_ok ir::verify code

fn long_arm %impure fn i32 impure fn i32 IrFunction \literal\count:
    let at IrSpan 13 0 1
    let otherwise add count 4
    let merge add count 6
    let mut code %Vec IrInstruction unwrap_ok v::with_capacity add count 8
    set code unwrap_ok v::push code IrInstruction IrOp::Input 0 at
    set code unwrap_ok v::push code IrInstruction IrOp::Const 0 at
    let condition IrBinary IrBinaryOp::Eq IrValueId 0 IrValueId 1
    set code unwrap_ok v::push code IrInstruction IrOp::Binary condition at
    let branch IrBranch IrValueId 2 otherwise merge
    set code unwrap_ok v::push code IrInstruction IrOp::If branch at
    let mut i 0
    while lt i count:
        do:
            set code unwrap_ok v::push code IrInstruction IrOp::Const literal at
            set i add i 1
    let arm IrElse IrValueId sub otherwise 1 merge
    set code unwrap_ok v::push code IrInstruction IrOp::Else arm at
    set code unwrap_ok v::push code IrInstruction IrOp::Const -7 at
    set code unwrap_ok v::push code IrInstruction IrOp::End IrValueId sub merge 1 at
    set code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId merge at
    unwrap_ok ir::verify code

fn build %impure fn i32 impure fn i32 impure fn i32 IrFunction \which\literal\count:
    match which:
${Object.keys(programs).map((_, i) => `        ${i}: sample_${i} literal`).join("\n")}
        ${names.indexOf("longArm")}: long_arm literal count
        ${names.indexOf("slots")}: large literal count false
        ${names.indexOf("wide")}: large literal count true
        _: chain literal count

fn reference %impure fn &IrFunction impure fn i32 impure fn ByteBuf i32 \function\argument\code:
    let mut i 0
    while lt i len &code:
        do:
            capture unwrap byte_at &code i
            set i add i 1
    free code
    match interpreter::evaluate function argument:
        Result::Ok value: value
        Result::Err failure:
            match failure.kind:
                IrRuntimeErrorKind::DivisionByZero: stopped_zero failure.index
                IrRuntimeErrorKind::Overflow: stopped_overflow failure.index
                IrRuntimeErrorKind::ArgumentCount _:
                    #intrinsic "unreachable"
                IrRuntimeErrorKind::Storage:
                    #intrinsic "unreachable"
`;

export type Trap = "zero" | "overflow";
type Sample<T> = (name: Program, literal: number, argument: number, expected: number | Trap, count?: number) => T;

// 毎回新しいインスタンスに入力を渡し、生成した命令、診断と参照実行器の計算結果を分けて受け取る。
function makeRunner(harness: string, sources: Record<string, string>) {
    let backend: { state: "pending" } | { state: "ready", module: WebAssembly.Module } = { state: "pending" };
    function execute(name: Program, literal: number, argument: number, count: number, ...options: number[]) {
        if (backend.state === "pending") backend = { state: "ready", module: compile(harness, sources) };
        const bytes: number[] = [];
        const stacks: number[] = [];
        const traps: [Trap, number][] = [];
        const limits: number[][] = [];
        const { main } = new WebAssembly.Instance(backend.module, {
            test: {
                capture(n: number) { assert.ok(Number.isInteger(n) && n >= 0 && n <= 255); bytes.push(n); },
                stack(n: number) { stacks.push(n); },
                zero(i: number) { traps.push(["zero", i]); return 0; },
                overflow(i: number) { traps.push(["overflow", i]); return 0; },
                limit(...fields: number[]) { limits.push(fields); return 0; },
            },
        }).exports;
        assert.ok(typeof main === "function");
        const result: number = main(names.indexOf(name), literal, argument, count, ...options);
        return { code: Buffer.from(bytes), stacks, traps, limits, result };
    }
    return execute;
}

function sequence<T>(sample: Sample<T>, count: number) {
    let a = 7;
    let b = -13;
    for (let i = 2; i < count; ++i) [a, b] = [b, (a + b) | 0];
    return sample("chain", -13, 7, b, count);
}

// 両側が停止する入力では、選択した側の演算位置を検査する。
function trapIndex(name: Program, kind: Trap) {
    return name === "trapped" ? (kind === "overflow" ? 6 : 10) : 2;
}

function branchCases<T>(sample: Sample<T>) {
    return [
        sample("guarded", 0, 0, 42), sample("guarded", 0, 4, 21), sample("guarded", 0, -3, -28),
        sample("nested", -7, -7, 42), sample("nested", -7, -8, 24), sample("nested", -7, 19, 19),
        sample("trapped", 0, -1, "overflow"), sample("trapped", 0, 0, "zero"),
        sample("longArm", 0x12345678, 0, 0x12345678, 260), sample("longArm", 0x12345678, 1, -7, 260),
    ];
}

function vectors<T>(sample: Sample<T>) {
    const results: T[] = [];
    const min = -2147483648;
    const max = 2147483647;
    for (const n of [min, min + 1, -65537, -256, -1, 0, 1, 255, 256, 2047, 2048, 4095, 4096, 65535,
                     65536, 0x12345678, 0x98761234 | 0, max]) {
        results.push(sample("identity", 0, n, n), sample("constant", n, 133, n));
    }
    for (const a of [min, -13, -1, 0, 1, 13, max]) {
        for (const b of [min, -7, -1, 0, 1, 7, max]) {
            const quotient = b === 0 ? "zero" : (a === min && b === -1) ? "overflow" : Math.trunc(a / b) | 0;
            const remainder = b === 0 ? "zero" : (a % b) | 0;
            results.push(sample("add", b, a, (a + b) | 0), sample("sub", b, a, (a - b) | 0),
                         sample("mul", b, a, Math.imul(a, b)), sample("div", b, a, quotient),
                         sample("rem", b, a, remainder), sample("eq", b, a, Number(a === b)),
                         sample("min", b, a, Math.min(a, b)));
        }
    }
    results.push(sample("repeat", 8, -6, -42), sample("eager", 0, 42, "zero"),
                 sample("eager", -1, min, "overflow"), sample("eager", 3, 42, 42));
    for (const count of [126, 127, 256, 257, 1022, 1023, 1024]) {
        results.push(sample("slots", 42, 3, 42, count));
    }
    for (const n of [min, 1, max]) results.push(sample("wide", 1, n, Math.min(1, n), 257));
    for (const n of [min, 1, max]) results.push(sample("wide", 1, n, Math.min(1, n), 1023));
    for (const n of [3, 4, 1024, 1025, 2048]) results.push(sequence(sample, n));
    results.push(sample("constant", 42, 9, 42), sample("add", 2, 9, 11));
    for (let i = 0; i < 256; ++i) results.push(sample("transform", 0, i, 3 * i + 1));
    results.push(...branchCases(sample));
    return results;
}

// 検査用のバイナリに生成コードと参照値を並べる。IR は NEPL の中だけで扱う。
function pack(run: { code: Buffer; frame: number; argument: number; result: number; traps: [Trap, number][] }) {
    const header = Buffer.alloc(20);
    header.writeUInt32LE(run.code.length, 0);
    header.writeUInt32LE(run.frame, 4);
    header.writeInt32LE(run.argument, 8);
    header.writeInt32LE(run.result, 12);
    const reason = run.traps.length === 0 ? 0 : run.traps[0][0] === "zero" ? 1 : 2;
    header.writeUInt32LE(reason, 16);
    return Buffer.concat([header, run.code]);
}

const fixture = { commonImports, support, makeRunner, sequence, vectors, pack, branchCases, trapIndex, buildProgram };
export type IrFixture = typeof fixture;
module.exports = fixture;

#!/usr/bin/env node
// 各言語の変換器から得た関数を合成し、同じ検証済み IR を参照実行器と Wasm 生成器に渡す。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources, rpnSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");

type Fragment = { language: "nepl" | "rpn"; file: number; arity: number; source: string };
type Step = { input: number } | { literal: number } | Fragment;
type Trap = "zero" | "overflow";
type Check = [args: number[], expected: number | Trap];
type Plan = { name: string; arity: number; steps: Step[]; checks: Check[] };

function checkNeplSource(source: string) {
    assert.doesNotMatch(source, /[()（）﹙﹚]/u, "生成した NEPL のソースに丸括弧が含まれている。");
}

function nepl(file: number, arity: number, declaration: string): Fragment {
    const source = `#entry f\n#target core\n#import "core/math/i32" as *\n// 演算子の位置は UTF-8 のバイト単位である。\nfn f ${declaration}\n`;
    checkNeplSource(source);
    return { language: "nepl", file, arity, source };
}

function rpn(file: number, arity: number, source: string): Fragment {
    return { language: "rpn", file, arity, source };
}

const affine = nepl(11, 1, String.raw`%fn i32 i32 \x: add mul x 3 1`);
const subtract = nepl(12, 2, String.raw`%fn i32 fn i32 i32 \a\b: sub a b`);
const answer = nepl(13, 0, String.raw`%fn void i32 \void: 42`);
const divide = nepl(14, 1, String.raw`%fn i32 i32 \d: div_s 37 d`);
const shift = rpn(21, 1, "x 4 -");
const square = rpn(22, 1, "x x *");
const choose = rpn(23, 3, "x0 0 < x1 x2 select");
const negate = rpn(24, 1, "x -1 /");
const second = rpn(25, 2, "x1");
const min = -2147483648;

// 両方の除算を評価する。後段が参照する値は第 2 引数だけである。
const left: Step[] = [{ input: 0 }, divide];
const right: Step[] = [{ input: 1 }, negate];
const singleFaults: Check[] = [[[0, 7], "zero"], [[3, min], "overflow"]];
const plans: Plan[] = [
    {
        name: "NEPL の返値を逆ポーランド記法の入力にする",
        arity: 1, steps: [{ input: 0 }, affine, shift],
        checks: [[[7], 18], [[-4], -15], [[2147483647], 2147483642]],
    },
    {
        name: "同じ二つの関数を逆順に適用する",
        arity: 1, steps: [{ input: 0 }, shift, affine],
        checks: [[[7], 10], [[-4], -23]],
    },
    {
        name: "入力を並べ替え、入れ子の計算と重複参照に同じ値を使う",
        arity: 4, steps: [
            { input: 2 }, affine, { input: 0 }, { literal: 7 }, subtract,
            subtract, square, { input: 2 }, subtract,
        ],
        // 3 x₂ + 8 − x₀ の二乗から x₂ を引く。x₁ と x₃ は使用しない。
        checks: [[[11, -9, 5, 42], 139], [[11, 1, 5, min], 139], [[8, 5, 2, 33], 34]],
    },
    {
        name: "引数なしの関数を適用しても直前の値を保持する",
        arity: 0, steps: [answer, rpn(26, 0, "6"), subtract],
        checks: [[[], 36]],
    },
    {
        name: "Select の条件、真の場合の返値、偽の場合の定数を区別する",
        arity: 2, steps: [{ input: 0 }, { input: 1 }, affine, { literal: -17 }, choose, shift],
        checks: [[[-1, 7], 18], [[0, 7], -21], [[1, -5], -21]],
    },
    {
        name: "第 1 引数が未使用でも NEPL のゼロ除算で評価を停止する",
        arity: 2, steps: [...left, ...right, second],
        checks: [...singleFaults, [[0, min], "zero"], [[3, 7], -7]],
    },
    {
        name: "適用順を逆にすると逆ポーランド記法のオーバーフローで停止する",
        arity: 2, steps: [...right, ...left, second],
        checks: [...singleFaults, [[0, min], "overflow"], [[3, 7], 12]],
    },
];

function contract(arity: number) {
    return `IrContract ${arity} 0 0 0 0 0`;
}

// 同じ関数を複数回適用する場合は共有借用を繰り返す。合成後の実行には元の関数を残さない。
function builder(plan: Plan, index: number) {
    const locals = new Map<Fragment, string>();
    const lines = [`let p0 join::start ${contract(plan.arity)} IrSpan 100 0 0`];
    for (const [i, step] of plan.steps.entries()) {
        let call: string;
        if ("input" in step) {
            call = `join::input p${i} ${step.input}`;
        } else if ("literal" in step) {
            call = `join::literal p${i} 0 ${step.literal}`;
        } else {
            const name = `f${step.file}`;
            if (!locals.has(step)) {
                const signature = step.language === "rpn" ? `IrSignature ${step.arity} ` : "";
                lines.push(`let ${name} unwrap_ok ${step.language}::compile ${signature}${step.file} ${JSON.stringify(step.source)}`);
                locals.set(step, name);
            }
            call = `join::apply p${i} &${name} ${contract(step.arity)}`;
        }
        lines.push(`let p${i + 1} ${call} IrSpan 100 ${i} ${i + 1}`);
    }
    for (const name of locals.values()) lines.push(`ir::free ${name}`);
    lines.push(`some unwrap_ok join::finish p${plan.steps.length}`);
    return `        ${index}:\n            ${lines.join("\n            ")}`;
}

const harness = String.raw`#entry main
#target core
#no_prelude
#import "../examples/compiler/rpn/frontend" as rpn
#import "neplg2/core/lower/ir" as nepl
#import "compiler/ir/model" as *
#import "compiler/ir/compose" as join
#import "compiler/ir/compose" as { IrContract }
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/ir/interpreter" as runtime
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "compiler/backend/wasm" as wasm
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *

#extern "test" "parameter" fn parameter %impure fn i32 impure fn i32 i32
#extern "test" "instruction" fn instruction %impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "value" fn record_value %impure fn i32 unit
#extern "test" "trap" fn record_trap %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "byte" fn record_byte %impure fn i32 unit

fn build %impure fn i32 Option IrFunction \which:
    match which:
${plans.map(builder).join("\n")}
        _: none

fn evaluate %impure fn &IrFunction impure fn i32 unit \f\row:
    let mut args %Vec i32 unwrap_ok v::new
    let mut i 0
    while lt i ir::arity f:
        do:
            let x parameter row i
            set args unwrap_ok v::push args x
            set i add i 1
    let result runtime::evaluate f &args
    v::free args
    match result:
        Result::Ok value: record_value value
        Result::Err error:
            let kind match error.kind:
                IrRuntimeErrorKind::DivisionByZero: 1
                IrRuntimeErrorKind::Overflow: 2
                _: -1
            let span error.span
            record_trap kind error.index span.file_id span.start span.end

fn send %impure fn ByteBuf unit \code:
    let mut i 0
    while lt i io_bytebuf_len &code:
        do:
            record_byte unwrap io_bytebuf_byte_at &code i
            set i add i 1
    io_bytebuf_free code

fn main %impure fn i32 impure fn i32 i32 \which\count:
    let f unwrap build which
    let n ir::arity &f
    let mut i 0
    while lt i ir::len &f:
        do:
            let item unwrap ir::get &f i
            let span item.span
            let kind match item.op:
                IrOp::Binary _: 1
                IrOp::Select _: 2
                _: 0
            instruction kind span.file_id span.start span.end
            set i add i 1
    let mut row 0
    while lt row count:
        do:
            evaluate &f row
            set row add row 1
    let bytes unwrap_ok wasm::emit &f
    ir::free f
    send bytes
    n
`;

type Span = [file: number, start: number, end: number];
type Failure = { kind: Trap; index: number; span: Span };

function location(fragment: Fragment, token: string): Span {
    const offset = fragment.source.lastIndexOf(token);
    assert.notEqual(offset, -1);
    const start = Buffer.byteLength(fragment.source.slice(0, offset));
    return [fragment.file, start, start + Buffer.byteLength(token)];
}

checkNeplSource(harness);
let compiler: WebAssembly.Module | undefined;

function generate(plan: Plan, which: number) {
    compiler ??= compile(harness, { ...compilerSources("neplg2/core/lower/"), ...rpnSources() });
    const results: (number | Failure)[] = [];
    const instructions: { kind: number; span: Span }[] = [];
    const bytes: number[] = [];
    const { main } = new WebAssembly.Instance(compiler, {
        test: {
            parameter(row: number, i: number) {
                assert.ok(row >= 0 && row < plan.checks.length);
                const [args] = plan.checks[row];
                assert.ok(i >= 0 && i < args.length);
                return args[i];
            },
            instruction(kind: number, file: number, start: number, end: number) {
                instructions.push({ kind, span: [file, start, end] });
            },
            value(value: number) { results.push(value); },
            trap(kind: number, index: number, file: number, start: number, end: number) {
                assert.ok(kind === 1 || kind === 2, `想定外の実行時エラー ${kind}`);
                results.push({ kind: kind === 1 ? "zero" : "overflow", index, span: [file, start, end] });
            },
            byte(value: number) {
                assert.ok(value >= 0 && value <= 255);
                bytes.push(value);
            },
        },
    }).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(which, plan.checks.length), plan.arity);
    assert.equal(results.length, plan.checks.length);
    const code = Uint8Array.from(bytes);
    assert.ok(WebAssembly.validate(code));
    const module = new WebAssembly.Module(code);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    assert.deepEqual(WebAssembly.Module.exports(module), [{ name: "main", kind: "function" }]);
    const run = new WebAssembly.Instance(module).exports.main;
    assert.ok(typeof run === "function");
    assert.equal(run.length, plan.arity);
    // x x * は上流の式を一度だけ評価し、得た値を二度参照する。
    for (const [fragment, kind, token] of [[subtract, 1, "sub"], [choose, 2, "select"]] as const) {
        const applications = plan.steps.filter(step => step === fragment);
        const operators = instructions.filter(item => item.kind === kind && item.span[0] === fragment.file);
        assert.deepEqual(operators.map(item => item.span), applications.map(() => location(fragment, token)));
    }
    return { run, instructions, results };
}

// 同じエンジンで片方の演算だけが失敗する二つの入力を先に試す。
// 両方が失敗する入力では、最初の演算と同じトラップで停止することを検査する。
for (const [i, plan] of plans.entries()) {
    test(plan.name, () => {
        const { run, instructions, results } = generate(plan, i);
        const messages = new Map<Trap, string>();
        for (const [row, [args, expected]] of plan.checks.entries()) {
            const reference = results[row];
            if (typeof expected === "number") {
                assert.equal(reference, expected);
                assert.equal(run(...args), reference);
                continue;
            }
            assert.ok(typeof reference !== "number");
            const span = expected === "zero" ? location(divide, "div_s") : location(negate, "/");
            assert.equal(reference.kind, expected);
            assert.deepEqual(reference.span, span);
            assert.deepEqual(instructions[reference.index], { kind: 1, span });
            assert.throws(() => run(...args), (error: unknown) => {
                assert.ok(error instanceof WebAssembly.RuntimeError);
                if (messages.has(expected)) assert.equal(error.message, messages.get(expected));
                messages.set(expected, error.message);
                return true;
            });
        }
        if (messages.size === 2) assert.notEqual(messages.get("zero"), messages.get("overflow"));
    });
}

#!/usr/bin/env node
// 文字列から検証済みモジュールを生成し、実行器で直接評価する。バイナリへの保存や外部プロセスを介さない。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { before, test }: typeof import("node:test") = require("node:test");
const { ready, compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");

const { header, unary, select, examples }: import("./higher_order_cases.cts").HigherOrderCases = require("./higher_order_cases.cts");
const annotated = Object.fromEntries(
    Object.entries(examples).map(([name, example]) => [name, example.body]),
) as Record<keyof typeof examples, string>;
const calculate = String.raw`fn calculate %fn i32 fn i32 i32 \a\b: add mul a a mul b 2
`;
const programs = {
    ...annotated,
    knownLeft: calculate + String.raw`fn run %fn i32 i32 \x: calculate 3 x
`,
    knownExpression: calculate + String.raw`fn run %fn i32 i32 \x: calculate add 1 2 x
`,
    knownRight: String.raw`fn run %fn i32 i32 \x: calculate x 4
` + calculate,
    knownBoth: calculate + String.raw`fn run %fn i32 i32 \x: calculate 3 4
`,
    knownNeither: calculate + String.raw`fn run %fn i32 i32 \x: calculate x x
`,
    knownBranch: String.raw`fn run %fn bool i32 \flag: quotient flag 0
fn quotient %fn bool fn i32 i32 \flag\x: if flag div_s 12 x 0
`,
    wrongInactiveFunction: unary + String.raw`fn run %fn i32 i32 \x: apply if true @step @predicate x
fn predicate %fn i32 bool \x: lt x 0
`,
    rejectPartial: unary + String.raw`fn run %fn i32 i32 \x: add factory @binary x
fn factory %fn fn bool fn i32 i32 i32 \g: apply g true 41
fn binary %fn bool fn i32 i32 \flag\x: if flag x 0
`,
    expectedScalar: String.raw`fn run %fn i32 i32 \x: add value x
fn value %fn void i32 \void: seed
fn seed %fn void bool \void: false
fn seed %fn void i32 \void: 41
`,
    wrongReference: String.raw`fn run %fn i32 i32 \x: x
fn pick %fn void fn i32 i32 \void: seed
fn seed %fn void i32 \void: 41
`,
    wrongFunction: String.raw`fn run %fn i32 i32 \x: x
fn pick %fn void fn bool i32 \void: read
fn read %fn i32 i32 \x: x
fn read %fn i32 bool \x: lt x 0
`,
    wrongType: String.raw`fn run %fn i32 i32 \x: %bool x
`,
    splitTyped: String.raw`fn run %fn i32 i32 \x:
    if true:
        then: add x
        %i32 1 2
`,
    forward: String.raw`fn run %fn i32 i32 \x: apply @step x
` + unary,
    nested: String.raw`fn run %fn i32 i32 \x: pair step x previous x
fn pair %fn i32 fn i32 i32 \a\b: sub a b
` + unary,
    shadowed: String.raw`fn run %fn i32 i32 \x: add x 1
fn add %fn i32 fn i32 i32 \a\b: sub a b
`,
    boolean: String.raw`fn run %fn i32 bool \x: smaller x 0
fn smaller %fn i32 fn i32 bool \x\y: lt x y
`,
    callback: String.raw`fn run %fn i32 i32 \x: twice @step x
fn twice %fn fn i32 i32 fn i32 i32 \f\x: f f x
` + unary,
    pass: String.raw`fn run %fn i32 i32 \x: pass @step x
fn pass %fn fn i32 i32 fn i32 i32 \f\x: apply @f x
` + unary,
    returned: unary + select + String.raw`fn run %fn i32 i32 \x: apply choose lt x 0 x
`,
    immediate: unary + select + String.raw`fn run %fn i32 i32 \x: choose lt x 0 x
`,
    zero: unary + String.raw`fn run %fn i32 i32 \x: pick x
fn pick %fn void fn i32 i32 \void: @step
`,
    recurse: String.raw`fn run %fn i32 i32 \x: sum x
fn sum %fn i32 i32 \n: if lt n 1 0 add n sum sub n 1
`,
    trap: String.raw`fn run %fn i32 i32 \x: apply @quotient x
fn quotient %fn i32 i32 \x: div_s 42 x
` + unary,
    forever: String.raw`fn run %fn i32 i32 \x: again x
fn again %fn i32 i32 \x: again x
`,
    unused: unary + String.raw`fn run %fn i32 i32 \x: x
fn other %fn i32 i32 \x: missing x
`,
    ambiguous: String.raw`fn run %fn i32 i32 \x: x
fn run %fn bool bool \x: x
`,
    impure: String.raw`fn run %fn i32 i32 \x: x
fn other %impure fn i32 i32 \x: x
`,
    mismatch: unary + String.raw`fn run %fn i32 i32 \x: apply @other x
fn other %fn bool i32 \b: if b 1 0
`,
    external: String.raw`fn run %fn fn i32 i32 fn i32 i32 \f\x: f x
`,
};
type Program = keyof typeof programs;
let compiler: WebAssembly.Module;

before(async () => {
    await ready;
    const cases = Object.values(programs).map((body, i) => `        ${i}: ${JSON.stringify(header + body)}`).join("\n");
    compiler = compile(String.raw`#entry main
#target core
#no_prelude
#import "neplg2/core/lower/ir" as nepl
#import "neplg2/core/lower/ir" as { NeplLowerErrorKind }
#import "compiler/ir/module" as ir
#import "compiler/ir/module" as { IrModule }
#import "compiler/ir/model" as { IrOp, IrBinaryOp }
#import "compiler/ir/optimize" as { IrOptimization }
#import "compiler/ir/module/interpreter" as runtime
#import "compiler/ir/module/interpreter" as { IrModuleRuntimeErrorKind }
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *

#extern "test" "diagnostic" fn diagnostic %impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32
#extern "test" "summary" fn summary %impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32

fn inspect %impure fn &IrModule unit \program:
    let entry ir::entry program
    let definition unwrap ir::definition program entry.index
    let body definition.code
    let mut calls 0
    let mut binary 0
    let mut shared 0
    let mut branches 0
    let mut i 0
    while lt i body.count:
        do:
            let row unwrap ir::instruction program add body.start i
            match row.op:
                IrOp::Call _: set calls add calls 1
                IrOp::If _: set branches add branches 1
                IrOp::Binary pair:
                    set binary add binary 1
                    match pair.kind:
                        IrBinaryOp::Mul:
                            if eq pair.left.index pair.right.index:
                                then: set shared add shared 1
                                else: unit
                        _: unit
                _: unit
            set i add i 1
    let _ summary calls binary shared branches
    unit

fn main %impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32 \id\x\mode\budget:
    let source match id:
${cases}
        _: ""
    let compiled if eq mode 0:
        then: nepl::compile_module 17 source
        else:
            let setting match mode:
                1: IrOptimization::Disabled
                2: IrOptimization::Standard
                _: IrOptimization::Bounded budget
            nepl::compile_module setting 17 source
    match compiled:
        Result::Err failure:
            let code match failure.kind:
                NeplLowerErrorKind::UnresolvedName: 1
                NeplLowerErrorKind::AmbiguousEntry: 2
                NeplLowerErrorKind::InvalidSignature: 3
                NeplLowerErrorKind::Call _: 4
                NeplLowerErrorKind::ModuleVerification _: 5
                NeplLowerErrorKind::UnsupportedExpression: 8
                _: -1
            diagnostic code failure.span.file_id failure.span.start failure.span.end
        Result::Ok module:
            if ne mode 0:
                then: inspect &module
                else: unit
            let result runtime::evaluate &module x
            ir::free module
            match result:
                Result::Ok value: value
                Result::Err error:
                    let code match error.kind:
                        IrModuleRuntimeErrorKind::Runtime kind:
                            match kind:
                                IrRuntimeErrorKind::DivisionByZero: 6
                                _: -2
                        IrModuleRuntimeErrorKind::DepthLimit _: 7
                        _: -3
                    diagnostic code error.span.file_id error.span.start error.span.end
`, compilerSources("neplg2/core/lower/", "neplg2/core/check/expr/", "neplg2/core/check/module/", "neplg2/core/resolve/type_resolver/"));
});

// 同じインスタンスで連続して実行し、一時的な引数表や呼び出し履歴が次の入力に混ざらないことを確認する。
function session(setting?: "disabled" | "standard" | number) {
    const mode = setting === undefined ? 0 : setting === "disabled" ? 1 : setting === "standard" ? 2 : 3;
    const budget = typeof setting === "number" ? setting : 0;
    const errors: Array<[number, number, number, number]> = [];
    let summary: [number, number, number, number] | undefined;
    const { main } = new WebAssembly.Instance(compiler, {
        test: {
            summary(calls: number, binary: number, shared: number, branches: number) {
                summary = [calls, binary, shared, branches];
                return 0;
            },
            diagnostic(code: number, file: number, start: number, end: number) {
                errors.push([code, file, start, end]);
                return 0;
            },
        },
    }).exports as { main(id: number, x: number, mode: number, budget: number): number };
    return (name: Program, x: number, expected: number, code?: number, token?: string) => {
        const input = Buffer.from(header + programs[name]);
        errors.length = 0;
        summary = undefined;
        const value = main(Object.keys(programs).indexOf(name), x, mode, budget);
        if (code === undefined) assert.deepEqual(errors, [], name);
        else {
            assert.equal(errors.length, 1, name);
            const [actual, file, start, end] = errors[0];
            assert.equal(actual, code, name);
            assert.equal(file, 17, name);
            assert.ok(0 <= start && start < end && end <= input.length, name);
            if (token !== undefined) assert.equal(input.subarray(start, end).toString(), token, name);
        }
        assert.equal(value, expected, name);
        return summary;
    };
}

test("検査済みの直接呼び出しで既知の実引数だけを部分評価する", () => {
    const before = session("disabled"), after = session("standard");
    // 呼び出し、二項演算、同じ値同士の乗算、分岐の順に、入口の命令を数える。
    for (const [name, x, expected, remaining] of [
        ["knownLeft", 5, 19, [0, 2, 0, 0]],
        ["knownRight", -5, 33, [0, 2, 1, 0]],
        ["knownBoth", -1, 17, [0, 0, 0, 0]],
        ["knownNeither", 3, 15, [1, 0, 0, 0]],
    ] as const) {
        assert.deepEqual(before(name, x, expected), [1, 0, 0, 0], name);
        assert.deepEqual(after(name, x, expected), remaining, name);
    }
    for (const run of [before, after]) {
        run("knownBranch", 0, 0);
        run("knownBranch", 1, 0, 6, "div_s");
    }
    assert.deepEqual(after("knownBranch", 0, 0), [0, 1, 0, 1]);
});

test("最適化の設定は定義の選択、未選択の節の検査、診断の位置を維持する", () => {
    assert.deepEqual(session("disabled")("knownExpression", 5, 19), [1, 1, 0, 0]);
    assert.deepEqual(session(0)("knownExpression", 5, 19), [1, 0, 0, 0]);
    assert.deepEqual(session(1)("knownExpression", 5, 19), [1, 0, 0, 0]);
    assert.deepEqual(session(128)("knownExpression", 5, 19), [0, 2, 0, 0]);
    const optimized = session("standard");
    assert.deepEqual(optimized("shadowed", 43, 42), [0, 1, 0, 0]);
    optimized("wrongInactiveFunction", 41, 0, 4, "predicate");
    optimized("unused", 0, 0, 1, "missing");
    optimized("impure", 0, 0, 3);
});

test("名前解決された直接呼び出しと複数の実引数の順序", () => {
    const run = session();
    run("forward", 41, 42);
    run("nested", -5, 2);
    run("shadowed", 43, 42);
    run("boolean", -1, 1);
    run("boolean", 1, 0);
});

test("関数値の受け渡し、返却、直後の適用", () => {
    const run = session();
    run("callback", 40, 42);
    run("pass", 41, 42);
    for (const name of ["returned", "immediate"] as const) {
        run(name, -43, -42);
        run(name, 43, 42);
    }
    run("zero", 41, 42);
});

test("型注釈を含む関数値と関数を返す仮引数を共通 IR で実行する", () => {
    const run = session();
    for (const name of Object.keys(examples) as Array<keyof typeof examples>) {
        for (const [input, expected] of examples[name].values) run(name, input, expected);
    }
});

test("単独の関数名で無引数呼び出しと関数参照を区別する", () => {
    const run = session();
    run("expectedScalar", 1, 42);
    run("wrongReference", 1, 0, 4, "seed");
    run("wrongFunction", 1, 0, 4, "read");
    run("bareNullary", 1, 42);
});

test("型の矛盾を注釈の範囲で示し、次の節の注釈を含む引数を消費しない", () => {
    const run = session();
    run("rejectPartial", 0, 0, 4, "binary");
    run("wrongType", 0, 0, 4, "%bool");
    run("splitTyped", 0, 0, 8, "1");
    run("typedReference", 41, 42);
});

test("選択されない枝の関数値も引数の期待型と照合する", () => {
    const run = session();
    assert.throws(() => compile(header + programs.wrongInactiveFunction), /\btype\./);
    run("wrongInactiveFunction", 41, 0, 4, "predicate");
    run("typedFunctionChoice", 43, 42);
});

test("再帰と呼び出し先のトラップの位置", () => {
    const run = session();
    run("recurse", 9, 45);
    run("forever", 1, 0, 7, "again");
    run("trap", 0, 0, 6, "div_s");
    run("trap", 1, 42);
});

test("未使用の宣言、entry の一意性、effect、引数型を検査する", () => {
    const run = session();
    run("unused", 0, 0, 1, "missing");
    run("ambiguous", 0, 0, 2);
    run("impure", 0, 0, 3);
    run("mismatch", 0, 0, 4);
    run("external", 0, 0, 5);
    run("forward", 41, 42);
});

#!/usr/bin/env node
// NEPL の各入力で生成した一つの関数を、参照実行器と独立した Wasm インスタンスで照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { beforeEach, test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");

const header = '#entry f\n#target core\n// 条件と分岐先の位置をバイト単位で調べる。\n';
const math = '#import "core/math/i32" as *\n';
const unary = (body: string, name = "x", imports = math) =>
    header + imports + `fn f %fn i32 i32 \\${name}:\n    ${body}\n`;
const programs = {
    guard: unary("if eq x 0 42 div_s 84 x"),
    nested: unary(`if:
        cond: lt x 0
        then:
            if eq x -1:
                then: 7
                else: rem_s 84 x
        else if:
            eq x 0
            then 42
            else div_s 84 x`),
    negative: unary("if cond lt x 0 then 1 else 0"),
    arithmetic: unary("add if eq x 0 42 1 1"),
    literal: unary("if false then div_s 1 0 else x", "x"),
    trap: unary("if eq x 0 then rem_s 1 x else div_s x -1"),
    unlabeled: unary("if:\n        true\n        x\n        0", "x", ""),
    zero: header + "fn f %fn void i32 \\void: if true 42 11\n",
    four: header + math + "fn f %fn i32 fn i32 fn i32 fn i32 i32 \\x\\y\\z\\w: if lt x y then z else w\n",
    shadowed: unary("if true eq 1", "eq"),
    wrongCall: unary("if eq eq 0 42 1", "eq"),
    noImport: unary("if eq x 0 42 1", "x", ""),
    wrongOrder: unary("if true else x then 0"),
    unknown: unary("if true then 42 else missing x"),
    type: unary("if true then 42 else eq x 0"),
    intCondition: unary("if x 0 1"),
    missing: unary("if true then 42"),
    surplus: unary("if true:\n        42\n        1\n        2"),
    extraStatement: unary("if true:\n        42\n        else:\n            3\n            4"),
    splitArgument: unary("if true:\n        then: add x\n        1 2"),
    splitCondition: unary("if:\n        eq x\n        0 1\n        2"),
    pipe: unary("if true:\n        then: 42\n        else: 1 |> mul 2"),
    discard: unary("if true:\n        then: 42\n        else: 1;"),
};
type Program = keyof typeof programs;
let compiler: WebAssembly.Module;

// テスト用の外部関数はバイト列と診断の観測に用いる。生成された関数は import を持たない。
beforeEach(() => {
    if (compiler) return;
    const cases = Object.values(programs).map((source, i) => `        ${i}: ${JSON.stringify(source)}`).join("\n");
    compiler = compile(String.raw`#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "compiler/backend/wasm" as wasm
#import "compiler/ir/verify" as ir
#import "compiler/ir/model" as { IrOp }
#import "compiler/ir/interpreter" as runtime
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "neplg2/core/lower/ir" as nepl
#import "neplg2/core/lower/ir" as { NeplLowerErrorKind }
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
#extern "test" "capture" fn capture %impure fn i32 unit
#extern "test" "literal" fn literal %impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "diagnostic" fn diagnostic %impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32

fn main %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32 \id\a\b\c\d:
    let source match id:
${cases}
        _: ""
    match nepl::compile 17 source:
        Result::Err e:
            let kind match e.kind:
                NeplLowerErrorKind::UnresolvedName: 1
                NeplLowerErrorKind::UnsupportedExpression: 2
                NeplLowerErrorKind::UnsupportedBody: 3
                NeplLowerErrorKind::Call _: 4
                _: -1
            diagnostic kind e.span.file_id e.span.start e.span.end
        Result::Ok f:
            let first unwrap ir::get &f 0
            match first.op:
                IrOp::Bool value:
                    let span first.span
                    literal if value 1 0 span.file_id span.start span.end
                _: unit
            let bytes unwrap_ok wasm::emit &f
            let mut i 0
            while lt i len &bytes:
                do:
                    capture unwrap byte_at &bytes i
                    set i add i 1
            free bytes
            let count ir::arity &f
            let args %Vec i32 unwrap_ok v::filled count 0
            if gt count 0:
                then: v::replace &args 0 a
                else: unit
            if eq count 4:
                then:
                    v::replace &args 1 b
                    v::replace &args 2 c
                    v::replace &args 3 d
                else: unit
            let reference runtime::evaluate &f &args
            v::free args
            ir::free f
            match reference:
                Result::Ok value: value
                Result::Err error:
                    let kind match error.kind:
                        IrRuntimeErrorKind::DivisionByZero: 5
                        IrRuntimeErrorKind::Overflow: 6
                        _: -2
                    diagnostic kind error.span.file_id error.span.start error.span.end
`, compilerSources("neplg2/core/lower/", "alloc/io/leb128", "alloc/io/endian/little"));
});

function run(name: Program, args: number[] = []) {
    const bytes: number[] = [];
    const errors: Array<[number, string]> = [];
    const literals: Array<[number, number, number, number]> = [];
    const source = Buffer.from(programs[name]);
    const { main } = new WebAssembly.Instance(compiler, {
        test: {
            capture: (byte: number) => bytes.push(byte),
            literal: (value: number, file: number, start: number, end: number) => literals.push([value, file, start, end]),
            diagnostic(kind: number, file: number, start: number, end: number) {
                assert.equal(file, 17);
                assert.ok(0 <= start && start < end && end <= source.length);
                errors.push([kind, source.subarray(start, end).toString()]);
                return 0;
            },
        },
    }).exports;
    const value = (main as CallableFunction)(Object.keys(programs).indexOf(name), ...args);
    return { code: Uint8Array.from(bytes), value, errors, literals };
}

test("真偽値の条件は元のリテラルの位置を持つ先頭の一命令である", () => {
    for (const [name, token, flag] of [["literal", "false", 0], ["unlabeled", "true", 1]] as const) {
        const start = Buffer.from(programs[name]).indexOf(token);
        const { errors, literals } = run(name, [42]);
        assert.deepEqual(errors, []);
        assert.deepEqual(literals, [[flag, 17, start, start + token.length]]);
    }
});

function check(name: Program, args: number[], expected: number | "zero" | "overflow") {
    const { code, value, errors } = run(name, args);
    assert.ok(WebAssembly.validate(code), JSON.stringify({ name, errors }));
    const module = new WebAssembly.Module(code);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const generated = new WebAssembly.Instance(module).exports.main as CallableFunction;
    assert.equal(generated.length, args.length);
    if (typeof expected === "number") {
        assert.deepEqual(errors, []);
        assert.equal(value, expected);
        assert.equal(generated(...args), value);
    } else {
        assert.deepEqual(errors, [expected === "zero" ? [5, "rem_s"] : [6, "div_s"]]);
        assert.throws(() => generated(...args), WebAssembly.RuntimeError);
    }
}

test("条件の真偽、符号付き比較、未選択の除算と入れ子を参照実行器と照合する", () => {
    for (const [x, expected] of [[0, 42], [-2, -42], [2, 42]]) check("guard", [x], expected);
    for (const [x, expected] of [[-1, 7], [-5, 4], [0, 42], [4, 21]]) check("nested", [x], expected);
    check("negative", [-2147483648], 1);
    check("negative", [2147483647], 0);
    check("literal", [-1], -1);
    check("unlabeled", [50], 50);
    check("arithmetic", [0], 43);
    check("arithmetic", [2], 2);
});

test("引数の個数と順序、選択した枝で発生する停止を保持する", () => {
    check("zero", [], 42);
    check("four", [1, 2, 42, -1], 42);
    check("four", [2, 1, 42, -1], -1);
    check("trap", [0], "zero");
    check("trap", [-2147483648], "overflow");
    check("trap", [4], -4);
});

function rejects(name: Program, kind: number, spelling?: string) {
    const { code, errors } = run(name);
    assert.equal(code.length, 0, name);
    assert.equal(errors.length, 1, name);
    assert.equal(errors[0][0], kind, JSON.stringify({ name, errors }));
    if (spelling !== undefined) assert.equal(errors[0][1], spelling, name);
}

test("定義 ID を使って比較演算と同名の引数を区別し、未選択の節も型検査する", () => {
    check("shadowed", [42], 42);
    rejects("wrongCall", 4);
    rejects("noImport", 1, "eq");
    rejects("unknown", 1, "missing");
    rejects("type", 4);
    rejects("wrongOrder", 2, "else");
    rejects("intCondition", 4);
    rejects("missing", 4);
});

test("節の境界をまたぐ引数、余分な文、末尾の値の破棄を拒否する", () => {
    rejects("surplus", 3, "2");
    rejects("extraStatement", 3, "4");
    rejects("splitArgument", 2, "1");
    rejects("splitCondition", 2, "0");
    rejects("pipe", 2, "|>");
    rejects("discard", 3, ";");
});

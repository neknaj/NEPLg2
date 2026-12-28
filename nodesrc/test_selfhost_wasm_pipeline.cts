#!/usr/bin/env node
// 二つのコンパイラに標準入力を渡し、検査用ホストが受け取ったバイナリを新しい Wasm インスタンスで実行する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { before, test }: typeof import("node:test") = require("node:test");
const { ready, compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { rpnSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");
const { inputs, compilerWithFaults }: import("./wasm_route_probe.cts").WasmRouteProbe = require("./wasm_route_probe.cts");

const root = path.resolve(__dirname, "..");
const sample = (name: string) => fs.readFileSync(path.join(root, "examples/compiler", name + ".nepl"), "utf8");
let nepl: WebAssembly.Module;
let rpn: WebAssembly.Module;
before(async () => {
    await ready;
    const files = loadStdlibVfsFromFs(path.join(root, "stdlib"));
    nepl = compile(sample("neplc"), files);
    rpn = compile(sample("rpn/main"), { ...files, ...rpnSources() }, false, "/examples/compiler/rpn/main.nepl");
});

const host: import("./compiler_stdio.cts").CompilerStdio = require("./compiler_stdio.cts");
type Channel = import("./compiler_stdio.cts").Channel;

// UTF-8 のバイト途中での分割と、短い書き込みの再試行を検査する。
function run(compiler: WebAssembly.Module, source: string | Buffer, fail: Channel = "none") {
    return host.invoke(compiler, source, { fail, readLimit: 7, writeLimit: 5 });
}

function program(expr: string) {
    return `#entry transform\n#target core\n#import "core/math/i32" as *\nfn transform %fn i32 i32 \\x: ${expr}\n`;
}

function emitted(compiler: WebAssembly.Module, source: string) {
    const {status, bytes, diagnostic} = run(compiler, source);
    assert.equal(status, 0, diagnostic || source);
    assert.equal(diagnostic, "");
    assert.ok(WebAssembly.validate(bytes));
    const module = new WebAssembly.Module(bytes);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    assert.deepEqual(WebAssembly.Module.exports(module), [{kind:"function", name:"main"}]);
    return {bytes, main:new WebAssembly.Instance(module).exports.main as (...args:number[])=>number};
}

// 検証済みの Wasm から表とその初期化を抽出する。命令や定数と混同しないよう、各セクションの長さを読む。
function tableSections(bytes: Buffer) {
    const result: string[] = [];
    let offset = 8;
    while (offset < bytes.length) {
        const id = bytes.readUInt8(offset++);
        if (id === 4) result.push("table");
        if (id === 9) result.push("element");
        let size = 0;
        for (let factor = 1; ; factor *= 128) {
            const byte = bytes.readUInt8(offset++);
            size += (byte & 127) * factor;
            if (byte < 128) break;
        }
        offset += size;
    }
    assert.equal(offset, bytes.length);
    return result;
}

test("前置式、パイプ、逆ポーランド記法から 3x + 1 を生成する", () => {
    const prefix = emitted(nepl, program("add mul x 3 1"));
    const pipe = emitted(nepl, sample("transform"));
    const postfix = emitted(rpn, "x 3 * 1 +");
    assert.deepEqual(pipe.bytes, prefix.bytes);
    assert.deepEqual(postfix.bytes, prefix.bytes);
    for (let x=0; x<256; x++) {
        for (const module of [prefix,pipe,postfix]) assert.equal(module.main(x), 3*x+1);
    }
});

test("公開する関数は宣言に従い、未使用の引数も位置を占める", () => {
    const zero = emitted(nepl, program("42").replace("%fn i32 i32 \\x", "%fn void i32 \\void"));
    assert.equal(zero.main.length, 0);
    assert.equal(zero.main(), 42);
    const four = emitted(nepl, program("add sub d b sub c a").replace("%fn i32 i32 \\x",
        "%fn i32 fn i32 fn i32 fn i32 i32 \\a\\b\\c\\d"));
    assert.equal(four.main.length, 4);
    assert.equal(four.main(1, 2, 3, 42), 42);
    const two = emitted(nepl, program("x").replace("%fn i32 i32 \\x", "%fn i32 fn i32 i32 \\_\\x"));
    assert.equal(two.main.length, 2);
    assert.equal(two.main(-1, 7), 7);

    const tooMany = run(nepl, program("x").replace("%fn i32 i32 \\x",
        "%fn i32 fn i32 fn i32 fn i32 fn i32 i32 \\a\\b\\c\\d\\x"));
    assert.equal(tooMany.status, 1);
    assert.equal(tooMany.bytes.length, 0);
    assert.match(tooMany.diagnostic, /wasm\.signature/);
    assert.match(tooMany.diagnostic, /0 to 4 arguments/);
    const unknown = run(rpn, "x1");
    assert.equal(unknown.status, 1);
    assert.equal(unknown.bytes.length, 0);
    assert.match(unknown.diagnostic, /x or x0/);
});

test("単一関数の自己再帰と bool の戻り値を保持する", () => {
    const source = program("if lt x 1 eq x 0 transform sub x 2").replace("%fn i32 i32", "%fn i32 bool");
    const {main} = emitted(nepl, source);
    assert.equal(main.length, 1);
    assert.equal(main(0), 1);
    assert.equal(main(7), 0);
    assert.equal(main(8), 1);
});

test("途中の宣言を entry に選び、同名の算術関数と後続の宣言を直接呼び出す", () => {
    const {bytes, main} = emitted(nepl, String.raw`#entry transform
#target core
#import "core/math/i32" as *
fn add %fn i32 fn i32 i32 \a\b: sub a b
fn transform %fn i32 fn i32 i32 \a\b: keep @scale add a scale b
fn scale %fn i32 i32 \x: mul x 3
fn keep %fn fn i32 i32 fn i32 i32 \_\value: value
`);
    assert.deepEqual(tableSections(bytes), []);
    assert.equal(main.length, 2);
    assert.equal(main(57, 5), 42);
    assert.equal(main(5, 57), -166);
});

const invoke = "fn invoke %fn fn i32 i32 fn i32 i32 \\f\\x: f x\n";

test("関数型の引数、返却、連続注釈に対して Rust 版とモジュール版が同じ値を返す", () => {
    const { header, examples }: import("./higher_order_cases.cts").HigherOrderCases = require("./higher_order_cases.cts");
    for (const [name, example] of Object.entries(examples)) {
        const source = header + example.body;
        const rust = new WebAssembly.Instance(compile(source)).exports.main as (x: number) => number;
        const { main, bytes } = emitted(nepl, source);
        assert.deepEqual(tableSections(bytes), ["table", "element"], name);
        for (const [input, expected] of example.values) {
            assert.equal(rust(input), expected, name);
            assert.equal(main(input), expected, name);
        }
    }
});

test("分岐から返された関数を間接呼び出しし、外部の bool 引数を検査する", () => {
    const {bytes, main} = emitted(nepl, String.raw`#entry transform
#target core
#import "core/math/i32" as *
fn quotient %fn i32 i32 \x: div_s 84 x
fn transform %fn i32 fn bool i32 \x\divide: invoke choose divide x
fn choose %fn bool fn i32 i32 \divide: if divide @quotient @double
fn double %fn i32 i32 \x: mul x 2
` + invoke);
    assert.deepEqual(tableSections(bytes), ["table", "element"]);
    assert.equal(main.length, 2);
    assert.equal(main(0, 0), 0);
    assert.equal(main(2, 0), 4);
    assert.equal(main(2, 1), 42);
    assert.throws(() => main(0, 1), WebAssembly.RuntimeError);
    for (const invalid of [-1, 2]) assert.throws(() => main(2, invalid), WebAssembly.RuntimeError);
});

const lo = -2147483648, hi = 2147483647;
const trap = Symbol("trap");
type Arithmetic = [string, string, (x:number)=>number | typeof trap];
const cases: Arithmetic[] = [
    ["x", "x", x=>x],
    ["-2147483648", "-2147483648", ()=>lo],
    ["sub 17 x", "17 x -", x=>(17-x)|0],
    ["add x x", "x x +", x=>(x+x)|0],
    ["mul x x", "x x *", x=>Math.imul(x,x)],
    ["div_s x -1", "x -1 /", x=>x===lo ? trap : (-x)|0],
    ["rem_s x -1", "x -1 %", ()=>0],
    ["div_s 29 x", "29 x /", x=>x===0 ? trap : (29/x)|0],
    ["rem_s -29 x", "-29 x %", x=>x===0 ? trap : (-29%x)|0],
    ["x |> mul 4 |> sub 7", "x 4 * 7 -", x=>(4*x-7)|0],
];
test("算術の境界値と例外を言語に依存しない期待値に照合する", () => {
    for (const [expr, postfix, expected] of cases) {
        const left = emitted(nepl, program(expr));
        const right = emitted(rpn, postfix);
        for (const x of [lo,lo+1,-33,-1,0,1,8,255,hi]) {
            const result = expected(x);
            for (const {main} of [left,right]) {
                if (result===trap) assert.throws(()=>main(x), WebAssembly.RuntimeError, expr);
                else assert.equal(main(x),result,expr);
            }
        }
    }
});

function rejects(source: string, code: string, token: string) {
    const {status,bytes,diagnostic} = run(nepl, source);
    const index = source.lastIndexOf(token);
    assert.notEqual(index, -1, token);
    const prefix = source.slice(0, index);
    const line = prefix.split("\n").length;
    const start = Buffer.byteLength(prefix);
    assert.equal(status, 1, source);
    assert.equal(bytes.length, 0);
    assert.ok(diagnostic.startsWith(`error[${code}]`), diagnostic);
    assert.ok(diagnostic.includes(`<stdin>:${line} (bytes ${start}..${start+Buffer.byteLength(token)})`), diagnostic);
    assert.match(diagnostic, /help: \S/);
    return diagnostic;
}

test("未使用の関数と関数値の型を検査し、途中の宣言でも誤りの位置を示す", () => {
    const header = "#entry transform\r\n#target core\r\n// 関数の型を検査する。\r\n";
    const identity = "fn transform %fn i32 i32 \\x: x\r\n";
    rejects(header + "fn unused %fn i32 i32 \\x: missing x\r\n" + identity,
        "resolve.identifier.undefined", "missing");
    const pick = "fn pick %fn void fn i32 i32 \\void: @transform\r\n";
    rejects(header + pick + "fn unused %fn void i32 \\void: pick true\r\n" + identity,
        "type.argument.mismatch", "true");

    // Wasm では bool と i32 が同じ表現になる。関数値の戻り型は変換前に照合する。
    const predicate = "fn predicate %fn i32 bool \\x: true\r\n";
    rejects(header + predicate + "fn transform %fn i32 i32 \\x: invoke @predicate x\r\n" + invoke,
        "type.overload.no_match", "predicate");
});

test("関数値を entry から受け渡す場合は公開できる型と宣言位置を示す", () => {
    const header = "#entry transform\n#target core\n";
    const receive = "fn transform %fn fn i32 i32 fn i32 i32 \\f\\x:";
    const send = "fn transform %fn void fn i32 i32 \\void:";
    for (const [declaration, body] of [
        [receive, "    f x\n"],
        [send, "    @identity\nfn identity %fn i32 i32 \\x: x\n"],
    ]) {
        const diagnostic = rejects(header + declaration + "\n" + body, "ir.entry", declaration);
        assert.match(diagnostic, /\bi32\b/);
        assert.match(diagnostic, /\bbool\b/);
    }
});

test("入力の位置と修正方法を標準エラーに出力し、失敗時に Wasm を生成しない", () => {
    for (const [src,code,token] of [
        ["//: 日本語\r\n"+program("bad x"), "resolve.identifier.undefined", "bad"],
        [program("0xZ"), "type.literal.int_invalid", "Z"],
        [program("1_000"), "resolve.identifier.undefined", "_000"],
        [program("x;"), "wasm.body", ";"],
    ] as const) {
        rejects(src, code, token);
    }
    for (const expr of ["x +", "1 2", "x 0 <", "不明", "2147483648"]) {
        const {status,bytes,diagnostic} = run(rpn,expr);
        assert.equal(status,1,expr);
        assert.equal(bytes.length,0);
        assert.match(diagnostic,/\S/);
    }
});

test("入出力失敗とコンパイル失敗の終了状態を区別する", () => {
    for (const channel of ["input","output","diagnostic"] as const) {
        const {status,bytes} = run(nepl, channel==="diagnostic" ? "" : program("x"),channel);
        assert.equal(status,2,channel);
        assert.equal(bytes.length,0);
    }
    const invalid = run(nepl,Buffer.from([0xff]));
    assert.equal(invalid.status,2);
    assert.equal(invalid.bytes.length,0);
    assert.match(invalid.diagnostic,/UTF-8/);
});

test("NEPL と逆ポーランド記法の CLI が共通の Wasm 生成器で生じた失敗を伝える", () => {
    const checked = new WebAssembly.Module(compilerWithFaults("neplc"));
    const postfix = new WebAssembly.Module(compilerWithFaults("rpn/main"));
    for (const [compiler, source, expected] of [
        [checked, inputs.identity, /^error\[wasm\.size\]/],
        [checked, inputs.indirect, /^error\[wasm\.length\]/],
        [checked, inputs.invalid, /^error\[resolve\.identifier\.undefined\]/],
        [postfix, "x", /Could not generate WebAssembly/],
    ] as const) {
        const result = run(compiler, source);
        assert.equal(result.status, 1, source);
        assert.equal(result.bytes.length, 0, source);
        assert.match(result.diagnostic, expected);
    }

    // 別の正しい入力は元の生成器まで到達する。失敗後も出力は通常の CLI と全バイト一致する。
    const direct = emitted(checked, inputs.direct);
    assert.deepEqual(direct.bytes, emitted(nepl, inputs.direct).bytes);
    assert.equal(direct.main(), 42);
    const expression = emitted(postfix, "x 1 +");
    assert.deepEqual(expression.bytes, emitted(rpn, "x 1 +").bytes);
    assert.equal(expression.main(41), 42);
    assert.equal(emitted(nepl, inputs.identity).main(37), 37);
    assert.equal(emitted(nepl, inputs.indirect).main(37), 37);
    assert.equal(emitted(rpn, "x").main(37), 37);
});

const { programs, missing }: import("../benchmarks/selfhost/inputs.cts").Examples =
    require("../benchmarks/selfhost/inputs.cts");
const { execute }: import("../benchmarks/selfhost/execute.cts").Engine =
    require("../benchmarks/selfhost/execute.cts");

test("二分再帰と平方和の生成結果および呼び出し費用の対照", () => {
    const { compileBytes }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
    for (const [name, program] of Object.entries(programs)) {
        const result = host.invoke(nepl, program.source);
        assert.equal(result.status, 0, result.diagnostic);
        assert.equal(result.diagnostic, "");
        assert.ok(result.times);
        const { input_ms, compiler_ms, output_ms, total_ms } = result.times;
        assert.ok(input_ms >= 0 && compiler_ms >= 0 && output_ms >= 0);
        assert.ok(Math.abs(input_ms + compiler_ms + output_ms - total_ms) < 1e-6);
        assert.deepEqual(result.bytes, emitted(nepl, program.source).bytes);
        const outcomes = [compileBytes(program.source), result.bytes].map(bytes => {
            const measured = execute(bytes, program, 1, 2, 2);
            assert.equal(measured.samples.length, 2);
            for (const sample of measured.samples) assert.equal(sample.calls, 2 * program.inputs.length);
            return measured.values;
        });
        assert.deepEqual(outcomes[0], outcomes[1], name);
    }
});

test("日本語のコメントを含む比較用入力の未定義名と UTF-8 範囲", () => {
    const { checkError }: import("../benchmarks/selfhost/compile.cts").Check =
        require("../benchmarks/selfhost/compile.cts");
    const result = host.invoke(nepl, missing.source);
    assert.ok(result.times);
    assert.equal(result.status, 1);
    assert.equal(result.bytes.length, 0);
    checkError(result.diagnostic);
    assert.equal(result.diagnostic, rejects(missing.source, missing.diagnostic.code, missing.token));
    assert.throws(() => compile(missing.source), (error: unknown) => typeof error === "string" && error.includes(missing.token));
});

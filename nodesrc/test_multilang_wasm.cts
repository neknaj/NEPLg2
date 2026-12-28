#!/usr/bin/env node
// 検証済みの同じ命令列を参照実行器と Wasm 生成器に渡し、実行結果とバイナリの両方を検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { checkWriteFailures }: import("./byte_builder_probe.cts").ByteBuilderProbe = require("./byte_builder_probe.cts");

const { compilerSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const sources = compilerSources("alloc/io/leb128", "alloc/io/endian/little");

const imports = String.raw`#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/backend/wasm" as wasm
#import "compiler/backend/wasm" as { WasmError }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
`;

function instructions(ops: string[]) {
    const pushes = ops.map(op => `    let code unwrap_ok v::push code IrInstruction ${op} span`);
    return [`    let code %Vec IrInstruction unwrap_ok v::with_capacity ${ops.length}`, ...pushes].join("\n");
}

const parameter = "IrOp::Input 0";
const constant = "IrOp::Const literal";
const binary = (name: string, a: number, b: number) =>
    `IrOp::Binary IrBinary IrBinaryOp::${name} IrValueId ${a} IrValueId ${b}`;
const choose = (condition: number, yes: number, no: number) =>
    `IrOp::Select IrChoice IrValueId ${condition} IrValueId ${yes} IrValueId ${no}`;
const returned = (index: number) => `IrOp::Return IrValueId ${index}`;

// 出力バッファを借用し、検査用の呼び出し元に各バイトを渡す。生成器にはホストの関数を渡さない。
function generator(code: string) {
    return compile(imports + String.raw`#import "compiler/ir/interpreter" as interpreter
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#extern "test" "capture" fn capture %impure fn i32 unit
#extern "test" "division_by_zero" fn division_by_zero %impure fn i32 i32
#extern "test" "overflow" fn overflow %impure fn i32 i32

fn main %impure fn i32 impure fn i32 impure fn i32 i32 \literal\input\count:
    let span IrSpan 1 2 3
${code}
    let function unwrap_ok ir::verify code
    let bytes unwrap_ok wasm::emit &function
    let mut index 0
    while lt index len &bytes:
        do:
            capture unwrap byte_at &bytes index
            set index add index 1
    free bytes
    let reference interpreter::evaluate &function input
    ir::free function
    match reference:
        Result::Ok value: value
        Result::Err error:
            match error.kind:
                IrRuntimeErrorKind::DivisionByZero: division_by_zero error.index
                IrRuntimeErrorKind::Overflow: overflow error.index
                IrRuntimeErrorKind::ArgumentCount _:
                    #intrinsic "unreachable"
                IrRuntimeErrorKind::Storage:
                    #intrinsic "unreachable"
`, sources);
}

type Trap = "division_by_zero" | "overflow";

function check(module: WebAssembly.Module, literal: number, input: number, expected: number | Trap,
               count = 0, trapIndex = 2) {
    const result: number[] = [];
    const errors: [Trap, number][] = [];
    const { main } = new WebAssembly.Instance(module, {
        test: {
            capture(b: number) { assert.ok(Number.isInteger(b) && b >= 0 && b <= 255); result.push(b); },
            division_by_zero(i: number) { errors.push(["division_by_zero", i]); return 0; },
            overflow(i: number) { errors.push(["overflow", i]); return 0; },
        },
    }).exports;
    assert.ok(typeof main === "function");
    const reference = main(literal, input, count);
    const bytes = Uint8Array.from(result);
    assert.ok(WebAssembly.validate(bytes));
    const executable = new WebAssembly.Module(bytes);
    assert.deepEqual(WebAssembly.Module.imports(executable), []);
    assert.deepEqual(WebAssembly.Module.exports(executable), [{ name: "main", kind: "function" }]);
    const run = new WebAssembly.Instance(executable, {}).exports.main;
    assert.ok(typeof run === "function");
    assert.equal(run.length, 1);
    if (typeof expected === "number") {
        assert.deepEqual(errors, []);
        assert.equal(reference, expected);
        assert.equal(run(input), reference);
    } else {
        assert.deepEqual(errors, [[expected, trapIndex]]);
        assert.throws(() => run(input), WebAssembly.RuntimeError);
    }
    return bytes;
}

function unsigned(value: number): number[] {
    const out = [];
    do {
        const low = value & 127;
        value >>>= 7;
        out.push(value ? low | 128 : low);
    } while (value);
    return out;
}

// 符号付き即値は、最後の 7 ビットの符号と残りの上位ビットが一致した位置を終端とする。
function signed(value: number) {
    const out = [];
    let x = BigInt(value);
    for (;;) {
        const low = Number(x & 127n);
        x >>= 7n;
        if (x === (low & 64 ? -1n : 0n)) return [...out, low];
        out.push(low | 128);
    }
}

test("i32.const の符号、最短の LEB128、32 ビットの両端を検査する", () => {
    const module = generator(instructions([constant, returned(0)]));
    const values = [-2147483648, -1, 0, 1, 2147483647];
    for (const edge of [64, 8192, 1048576, 134217728]) values.push(-edge - 1, -edge, edge - 1, edge);
    for (const value of values) {
        const bytes = check(module, value, 777, value);
        assert.deepEqual(Array.from(bytes.slice(34)), [
            1, 1, 0x7f, 0x41, ...signed(value), 0x21, 1, 0x20, 1, 0x0f, 0x0b,
        ]);
    }
});

test("算術の桁あふれ、符号付き除算、剰余、トラップを参照実行器と照合する", () => {
    const cases: [string, [number, number, number | Trap][]][] = [
        ["Add", [[2147483647, 1, -2147483648], [42, -9, 33]]],
        ["Sub", [[-2147483648, 1, 2147483647], [9, 42, -33]]],
        ["Mul", [[-2147483648, -1, -2147483648], [70000, 70000, Math.imul(70000, 70000)]]],
        ["DivS", [[-43, 6, -7], [43, -6, -7], [1, 0, "division_by_zero"], [-2147483648, -1, "overflow"]]],
        ["RemS", [[-43, 6, -1], [43, -6, 1], [1, 0, "division_by_zero"], [-2147483648, -1, 0]]],
    ];
    for (const [op, samples] of cases) {
        const module = generator(instructions([parameter, constant, binary(op, 0, 1), returned(2)]));
        for (const [input, literal, expected] of samples) check(module, literal, input, expected);
    }
});

test("同じ値への複数の参照、符号付き比較、等値比較、select の順序を検査する", () => {
    const module = generator(instructions([
        parameter, constant, parameter, binary("Mul", 0, 2), binary("LtS", 0, 1),
        choose(4, 3, 1), binary("Eq", 0, 1), choose(6, 0, 5), returned(7),
    ]));
    check(module, -3, -8, 64);
    check(module, -3, -3, -3);
    check(module, -3, 6, -3);
    const compare = generator(instructions([
        parameter, constant, binary("Eq", 0, 1), "IrOp::Const 41", "IrOp::Const 42",
        choose(2, 3, 4), returned(5),
    ]));
    check(compare, 14, 14, 41);
    check(compare, 14, 15, 42);
});

test("選ばれない値を定義した演算でも先にトラップする", () => {
    const module = generator(instructions([
        parameter, constant, binary("DivS", 0, 1), binary("Eq", 0, 0),
        choose(3, 0, 2), returned(4),
    ]));
    check(module, 2, 41, 41);
    check(module, 0, 41, "division_by_zero");
});

const branch = (condition: number, otherwise: number, merge: number) =>
    `IrOp::If IrBranch IrValueId ${condition} ${otherwise} ${merge}`;
const alternative = (value: number, merge: number) => `IrOp::Else IrElse IrValueId ${value} ${merge}`;
const end = (value: number) => `IrOp::End IrValueId ${value}`;

test("条件を先に評価し、選んだ側の除算と剰余だけが停止する", () => {
    const cases = [
        [parameter, "IrOp::Const 0", binary("Eq", 0, 1), branch(2, 5, 8),
         "IrOp::Const 42", alternative(4, 8), "IrOp::Const 84", binary("DivS", 6, 0), end(7), returned(8)],
        [parameter, "IrOp::Const 0", binary("LtS", 0, 1), branch(2, 7, 8),
         "IrOp::Const -2147483648", constant, binary("DivS", 4, 5), alternative(6, 8), end(0), returned(8)],
        [parameter, "IrOp::Const 0", binary("Eq", 0, 1), branch(2, 7, 8),
         "IrOp::Const -2147483648", constant, binary("RemS", 4, 5), alternative(6, 8), end(0), returned(8)],
        [parameter, "IrOp::Const 7", binary("DivS", 1, 0), binary("Eq", 2, 0), branch(3, 5, 6),
         alternative(0, 6), end(1), returned(6)],
    ];
    const arms = cases.map((ops, i) => `        ${i}:\n${instructions(ops).replace(/^/gm, "        ")}\n            code`);
    const module = generator(`    let code match count:\n${arms.join("\n")}\n        _:\n            #intrinsic "unreachable"`);
    for (const [x, expected] of [[0, 42], [1, 84], [-2, -42], [-2147483648, 0]]) {
        check(module, 0, x, expected, 0);
    }
    check(module, -1, 0, 0, 1);
    check(module, 0, 11, 11, 1);
    check(module, -1, -1, "overflow", 1, 6);
    check(module, 0, -1, "division_by_zero", 1, 6);
    check(module, 1, -1, -2147483648, 1);
    check(module, 0, 1, 1, 2);
    check(module, 0, 0, "division_by_zero", 2, 6);
    check(module, -1, 0, 0, 2);
    check(module, 0, 0, "division_by_zero", 3, 2);
    check(module, 0, 2, 7, 3);
});

test("両側に入れ子の分岐を置き、外側の値と合流した値を同時に使う", () => {
    const module = generator(instructions([
        parameter, "IrOp::Const 0", binary("LtS", 0, 1), branch(2, 11, 19),
        "IrOp::Const -1", binary("Eq", 0, 4), branch(5, 8, 10),
        "IrOp::Const 7", alternative(7, 10), "IrOp::Const 9", end(9), alternative(10, 19),
        binary("Eq", 0, 1), branch(12, 15, 18),
        "IrOp::Const 42", alternative(14, 18), "IrOp::Const 84", binary("DivS", 16, 0), end(17), end(18),
        binary("Add", 0, 19), returned(20),
    ]));
    for (const [x, expected] of [[-1, 6], [-2, 7], [0, 42], [2, 44], [2147483647, 2147483647]]) {
        check(module, 0, x, expected);
    }
});

test("合流先のローカル変数の添字が LEB128 の境界を越えても値を取り出せる", () => {
    const module = generator(String.raw`    let mut code %Vec IrInstruction unwrap_ok v::with_capacity add count 7
    let merge add count 5
    set code unwrap_ok v::push code IrInstruction IrOp::Input 0 span
    set code unwrap_ok v::push code IrInstruction IrOp::Const literal span
    let pair IrBinary IrBinaryOp::LtS IrValueId 0 IrValueId 1
    set code unwrap_ok v::push code IrInstruction IrOp::Binary pair span
    set code unwrap_ok v::push code IrInstruction IrOp::If IrBranch IrValueId 2 4 merge span
    set code unwrap_ok v::push code IrInstruction IrOp::Else IrElse IrValueId 0 merge span
    let mut i 0
    while lt i count:
        do:
            set code unwrap_ok v::push code IrInstruction IrOp::Const i span
            set i add i 1
    set code unwrap_ok v::push code IrInstruction IrOp::End IrValueId 1 span
    set code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId merge span`);
    for (const count of [0, 1, 23, 24, 121, 122, 16377, 16378]) {
        const bytes = check(module, 19, 23, 19, count);
        check(module, 19, -4, -4, count);
        const local = unsigned(count + 6);
        const suffix = [0x20, 2, 0x0b, 0x21, ...local, 0x20, ...local, 0x0f, 0x0b];
        assert.deepEqual(Array.from(bytes.slice(-suffix.length)), suffix);
    }
});

test("本体長、コードセクション長、ローカル変数の個数と添字を独立に符号化する", () => {
    const module = generator(String.raw`    let mut code %Vec IrInstruction unwrap_ok v::with_capacity add count 1
    let mut i 0
    while lt i count:
        do:
            let value if eq i 0 literal 0
            set code unwrap_ok v::push code IrInstruction IrOp::Const value span
            set i add i 1
    set code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId sub count 1 span`);
    for (const [n, first] of [[29, 8192], [29, 1048576], [30, 0], [30, 64], [127, 0], [128, 0], [16383, 0], [16384, 0],
                              [3299, 1048576], [3299, 134217728], [3300, 64], [3300, 8192]]) {
        const bytes = check(module, first, 123, 0, n);
        const body = [1, ...unsigned(n), 0x7f];
        for (let i = 1; i <= n; i++) body.push(0x41, ...signed(i === 1 ? first : 0), 0x21, ...unsigned(i));
        body.push(0x20, ...unsigned(n), 0x0f, 0x0b);
        const code = [1, ...unsigned(body.length), ...body];
        assert.deepEqual(Array.from(bytes.slice(30)), [10, ...unsigned(code.length), ...code]);
    }
});

// 通常の生成器を外部関数なしで実行する。失敗の後も同じ関数を借用できることを検査する。
const twice = imports + String.raw`
fn attempt %impure fn &IrFunction i32 \function:
    match wasm::emit function:
        Result::Ok bytes:
            let size len &bytes
            free bytes
            size
        Result::Err error:
            match error:
                WasmError::Buffer kind:
                    match kind:
                        StdErrorKind::OutOfMemory: -1
                        StdErrorKind::InvalidOperation: -2
                        _: -3
                WasmError::LengthMismatch: -4
                _: -5

fn main %impure fn i32 i32 \literal:
    let span IrSpan 3 12 14
${instructions([constant, returned(0)])}
    let function unwrap_ok ir::verify code
    let first attempt &function
    let second attempt &function
    let n ir::len &function
    ir::free function
    if ne n 2:
        then: -6
        else: if eq second 45 first -7
`;

test("外部関数なしで同じ関数を再利用し、確保失敗後も所有する領域をすべて解放する", () => {
    const plain = compile(twice, sources);
    assert.deepEqual(WebAssembly.Module.imports(plain), []);
    const { main } = new WebAssembly.Instance(plain, {}).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(42), 45);

    const traced = compile(twice, { ...sources, ...allocatorFiles() });
    const ok = observe(traced, 42);
    assert.equal(ok.result, 45);
    assert.equal(ok.live.size, 0);
    assert.deepEqual(ok.requests.slice(-2), [45, 45]);
    const failed = observe(traced, 42, ok.requests.length - 1);
    assert.equal(failed.result, -1);
    assert.deepEqual(failed.requests, ok.requests);
    assert.equal(failed.live.size, 0);
});

test("バッファへの書き込みが失敗した場合と長さが一致しない場合に途中の出力を解放する", () => {
    checkWriteFailures(twice, sources, 42, [0, 7, 13, 21, 31, 42, 44], {
        invalidOperation: -2, lengthMismatch: -4,
    });
});

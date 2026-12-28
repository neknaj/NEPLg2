#!/usr/bin/env node
// 一つの関数を全生成器で共有し、出力を解放した後で同じ関数の参照値を求める。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { spawnSync }: typeof import("node:child_process") = require("node:child_process");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { pack }: import("./ir_fixture.cts").IrFixture = require("./ir_fixture.cts");
type Trap = import("./ir_fixture.cts").Trap;

const { compilerSources, rpnSources, mixedSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const files = { ...compilerSources("neplg2/core/lower/"), ...rpnSources(), ...mixedSources() };

const inputs = [
    ["nepl", '#entry transform\n#target core\n#import "core/math/i32" as *\nfn transform %fn i32 i32 \\x: add mul x 3 1\n', 7, 22],
    ["rpn", "x 3 * 1 +", 7, 22],
    ["rpn", "x", -2147483648, -2147483648],
    ["rpn", "x 3 * 1 +", 2147483647, 2147483646],
    ["rpn", "x 0 < x 1 select", -1, -1],
    ["rpn", "x 0 < x 1 select", 11, 1],
    ["rpn", "x 2 /", -13, -6],
    ["rpn", "x -1 %", -2147483648, 0],
    ["rpn", "x 0 /", 7, "zero"],
    ["rpn", "x 0 %", -2147483648, "zero"],
    ["rpn", "x -1 /", -2147483648, "overflow"],
    ["mixed", "add 色 0 0 add 250 10 x", 1, 5],
    ["mixed", "add byte minus 10 3 minus x", 2, 5],
    ["mixed", "add byte add 250 low add x 3 1", 7, 5],
    ["mixed", "色 low x low minus x minus 0 1", -1, 0xff01ff],
    ["mixed", "add x byte low x", -2147483648, -2147483648],
    ["mixed", "byte low x", 2147483647, 255],
    ["nepl", '#entry transform\n#target core\nfn transform %fn i32 i32 \\x: if true x 17\n', 42, 42],
    ["nepl", '#entry transform\n#target core\nfn transform %fn i32 i32 \\x: if false 17 x\n', -9, -9],
] as const;

// NEPL の仮引数の位置は宣言から決まり、RPN では入力添字を式中に直接記述する。
const equivalent = [
    ["%fn void i32 \\void: 42", "42", [], 42],
    ["%fn i32 fn i32 i32 \\_\\b: b", "x1", [13, -2147483648], -2147483648],
    ["%fn i32 fn i32 fn i32 i32 \\a\\_\\c: c |> add a", "x2 x0 +", [19, -5, 23], 42],
    ["%fn i32 fn i32 fn i32 fn i32 i32 \\a\\b\\c\\d: add sub d b sub c a", "x3 x1 - x2 x0 - +", [1, 2, 3, 42], 42],
    ["%fn i32 fn i32 fn i32 fn i32 i32 \\_\\_\\_\\_: 7", "7", [11, 22, 33, 44], 7],
    ["%fn i32 fn i32 i32 \\add\\value: sub value add", "x1 x0 -", [-12, 30], 42],
] as const;

const native = [
    ["thumb", "thumb::emit", "thumb::stack_size", "thumb"],
    ["aarch64", "arm::emit", "arm::stack_size", "aarch64"],
    ["rv32", "rv::emit", "rv::stack_size", "riscv", "32"],
    ["rv64", "rv::emit", "rv::stack_size", "riscv", "64"],
    ["ia32", "x::emit", "x::stack_size", "x86", "I386SysV"],
    ["amd64", "x::emit", "x::stack_size", "x86", "AMD64SysV"],
    ["windows", "x::emit", "x::stack_size", "x86", "WindowsX64"],
] as const;

const harness = String.raw`#entry main
#target core
#no_prelude
#import "../examples/compiler/rpn/frontend" as rpn
#import "../examples/compiler/mixed/frontend" as mixed
#import "neplg2/core/lower/ir" as nepl
#import "compiler/ir/model" as { IrSignature }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/ir/interpreter" as interpreter
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "compiler/backend/arm/thumb" as thumb
#import "compiler/backend/wasm" as wasm
#import "compiler/backend/arm/aarch64" as arm
#import "compiler/backend/riscv" as rv
#import "compiler/backend/riscv" as { RiscvTarget }
#import "compiler/backend/x86" as x
#import "compiler/backend/x86" as { X86Target }
#import "compiler/backend/object" as object
#import "compiler/backend/object" as { ObjectTarget }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *

#extern "test" "parameter" fn read_argument %impure fn i32 i32
#extern "test" "begin" fn begin %impure fn i32 impure fn i32 unit
#extern "test" "capture" fn capture %impure fn i32 unit
#extern "test" "stopped" fn stopped %impure fn i32 impure fn i32 i32

fn load %impure fn i32 Option IrFunction \which:
    match which:
${inputs.map(([language, source], i) => `        ${i}: some unwrap_ok ${language}::compile 0 ${JSON.stringify(source)}`).join("\n")}
${equivalent.flatMap(([declaration, expression, args], i) => {
    const j = inputs.length + i * 2;
    const source = `#entry f\n#target core\n#import "core/math/i32" as *\nfn f ${declaration}\n`;
    return [`        ${j}: some unwrap_ok nepl::compile 0 ${JSON.stringify(source)}`,
            `        ${j + 1}: some unwrap_ok rpn::compile IrSignature ${args.length} 0 ${JSON.stringify(expression)}`];
}).join("\n")}
        _: none

fn send %impure fn ByteBuf impure fn i32 unit \code\frame:
    let n len &code
    begin n frame
    let mut i 0
    while lt i n:
        do:
            capture unwrap byte_at &code i
            set i add i 1
    free code

fn main %impure fn i32 impure fn i32 i32 \which\argument:
    let f unwrap load which
${native.map(([, emit, stack, cpu, option]) => {
    const abi = cpu === "x86" ? " X86Target::" + option : "";
    const target = cpu === "riscv" ? ` RiscvTarget::RV${option}IM` : abi;
    return `    send unwrap_ok ${emit} &f${target} unwrap_ok ${stack} &f${abi}`;
}).join("\n")}
    send unwrap_ok object::emit &f ObjectTarget::AMD64Elf "transform" 0
    send unwrap_ok object::emit &f ObjectTarget::AMD64Coff "transform" 0
    send unwrap_ok wasm::emit &f 0
    let count ir::arity &f
    let result if eq count 1:
        then: interpreter::evaluate &f argument
        else:
            let mut args %Vec i32 unwrap_ok v::new
            let mut i 0
            while lt i count:
                do:
                    set args unwrap_ok v::push args read_argument i
                    set i add i 1
            let value interpreter::evaluate &f &args
            v::free args
            value
    ir::free f
    match result:
        Result::Ok value: value
        Result::Err error:
            match error.kind:
                IrRuntimeErrorKind::DivisionByZero: stopped 1 error.index
                IrRuntimeErrorKind::Overflow: stopped 2 error.index
                IrRuntimeErrorKind::ArgumentCount _: stopped 3 error.index
                IrRuntimeErrorKind::Storage: stopped 4 error.index
`;

type Block = { code: Buffer; frame: number };
type Run = { blocks: Block[]; argument: number; result: number; traps: [Trap, number][] };

function sample(module: WebAssembly.Module, which: number): Run {
    const extra = which < inputs.length ? undefined : equivalent[Math.floor((which - inputs.length) / 2)];
    const source = extra ? extra[0] : inputs[which][1];
    const argument = extra ? 0 : inputs[which][2];
    const expected = extra ? extra[3] : inputs[which][3];
    const blocks: Block[] = [];
    const traps: [Trap, number][] = [];
    let index = 0;
    const { main } = new WebAssembly.Instance(module, {
        test: {
            parameter(i: number) {
                assert.ok(extra && i >= 0 && i < extra[2].length);
                return extra[2][i];
            },
            begin(size: number, frame: number) {
                if (blocks.length > 0) assert.equal(index, blocks[blocks.length - 1].code.length);
                assert.ok(size > 0 && size <= 65536 && frame >= 0);
                blocks.push({ code: Buffer.alloc(size), frame });
                index = 0;
            },
            capture(value: number) {
                const { code } = blocks[blocks.length - 1];
                assert.ok(index < code.length && value >= 0 && value <= 255);
                code[index++] = value;
            },
            stopped(kind: number, at: number) {
                assert.ok(kind === 1 || kind === 2);
                traps.push([kind === 1 ? "zero" : "overflow", at]);
                return 0;
            },
        },
    }).exports;
    assert.ok(typeof main === "function");
    const result: number = main(which, argument);
    assert.equal(blocks.length, native.length + 3);
    assert.equal(index, blocks[blocks.length - 1].code.length);
    assert.deepEqual(traps, typeof expected === "number" ? [] : [[expected, 2]], source);
    if (typeof expected === "number") assert.equal(result, expected, source);
    return { blocks, result, argument, traps };
}

let compiled: WebAssembly.Module | undefined;
function generator() {
    assert.doesNotMatch(harness, /[\u0028\u0029\uFE59\uFE5A\uFF08\uFF09]/u);
    return compiled ??= compile(harness, files);
}

let runs: Run[] | undefined;
function generate() {
    if (!runs) {
        const module = generator();
        runs = inputs.map((_, index) => sample(module, index));
    }
    return runs;
}

test("NEPL と逆ポーランド記法で同じ式を渡すと全対象で同じ出力を得る", () => {
    const [nepl, rpn] = generate();
    assert.deepEqual(nepl, rpn);
});

test("引数なし、未使用の位置、引数の並べ替えを含む NEPL と RPN から全対象で同じ出力を得る", () => {
    for (const [i, [source, , args, expected]] of equivalent.entries()) {
        const which = inputs.length + i * 2;
        const nepl = sample(generator(), which);
        const rpn = sample(generator(), which + 1);
        assert.deepEqual(nepl, rpn, source);
        const wasm = Uint8Array.from(nepl.blocks[native.length + 2].code);
        assert.ok(WebAssembly.validate(wasm));
        const {main} = new WebAssembly.Instance(new WebAssembly.Module(wasm)).exports;
        assert.ok(typeof main === "function");
        assert.equal(main.length, args.length);
        assert.equal(main(...args), expected);
    }
});

test("機械語とオブジェクト内の命令列が一致し、Wasm の実行結果と停止条件が参照実行器に一致する", () => {
    for (const {blocks, result, argument, traps} of generate()) {
        const [elf, coff, wasm] = blocks.slice(native.length).map(block => block.code);
        const linux = blocks[native.findIndex(([name]) => name === "amd64")].code;
        const windows = blocks[native.findIndex(([name]) => name === "windows")].code;
        // ELF の先頭の実セクションと COFF の唯一のセクションは .text である。
        const text = Number(elf.readBigUInt64LE(40)) + elf.readUInt16LE(58);
        const start = Number(elf.readBigUInt64LE(text + 24));
        const size = Number(elf.readBigUInt64LE(text + 32));
        assert.equal(size, linux.length);
        assert.deepEqual(elf.subarray(start, start + size), linux);
        const raw = coff.readUInt32LE(40);
        assert.equal(coff.readUInt32LE(36), windows.length);
        assert.deepEqual(coff.subarray(raw, raw + windows.length), windows);
        const bytes = Uint8Array.from(wasm);
        assert.ok(WebAssembly.validate(bytes));
        const { main } = new WebAssembly.Instance(new WebAssembly.Module(bytes), {}).exports;
        assert.ok(typeof main === "function");
        if (traps.length) assert.throws(() => main(argument), WebAssembly.RuntimeError);
        else assert.equal(main(argument), result);
    }
});

test("同じ関数から得た七つの機械語を二つのアドレスで実行する", t => {
    if (process.env.NEPL_TARGETS_EMULATE !== "1") {
        t.skip("Python に unicorn==2.1.4 を導入し、NEPL_TARGETS_EMULATE=1 で実行する");
        return;
    }
    const python = process.env.NEPL_PYTHON ?? "python";
    const probe = spawnSync(python, ["-X", "utf8", "-c", "from unicorn import UC_ARCH_ARM64, UC_MODE_RISCV64, UC_ARCH_X86; from unicorn.arm_const import UC_CPU_ARM_CORTEX_M33"], { encoding: "utf8" });
    if ((probe.error && "code" in probe.error && probe.error.code === "ENOENT") || /(?:ImportError|ModuleNotFoundError)/.test(probe.stderr)) {
        t.skip("NEPL_PYTHON に Python のパスを指定し、unicorn==2.1.4 を導入する");
        return;
    }
    assert.equal(probe.status, 0, String(probe.error ?? probe.stderr));
    const cases = generate();
    for (const [i, [name, , , cpu, option]] of native.entries()) {
        const file = path.resolve(__dirname, `../tests/compiler/${cpu}_emulator.py`);
        const args = ["-X", "utf8", file];
        if (option) args.push(option);
        const input = Buffer.concat(cases.map(run => pack({ ...run, ...run.blocks[i] })));
        const output = spawnSync(python, args, {input, encoding: "utf8"});
        assert.equal(output.status, 0, String(output.error ?? output.stderr));
        assert.equal(Number(output.stdout.trim()), cases.length * 2);
        t.diagnostic(`${name} で ${cases.length} 入力を 2 箇所に配置して照合した`);
    }
});

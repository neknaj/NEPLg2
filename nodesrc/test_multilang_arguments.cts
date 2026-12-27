#!/usr/bin/env node
// 複数の引数を持つ同じ関数を復元し、Wasm と各 ABI のオブジェクトを比較する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { spawnSync }: typeof import("node:child_process") = require("node:child_process");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

const { compilerSources, rpnSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const files = { ...compilerSources(), ...rpnSources() };

const targets = [
    ["i386", "ObjectTarget::I386Elf", "x::stack_size &f X86Target::I386SysV"],
    ["amd64", "ObjectTarget::AMD64Elf", "x::stack_size &f X86Target::AMD64SysV"],
    ["windows", "ObjectTarget::AMD64Coff", "x::stack_size &f X86Target::WindowsX64"],
    ["thumb", "ArmElf::CortexM33", "thumb::stack_size &f"],
    ["aarch64", "ArmElf::Aarch64", "arm::stack_size &f"],
    ["rv32im", "RiscvTarget::RV32IM", "rv::stack_size &f"],
    ["rv64im", "RiscvTarget::RV64IM", "rv::stack_size &f"],
    ["rv32i", "RiscvTarget::RV32I", "rv::stack_size &f"],
    ["rv64i", "RiscvTarget::RV64I", "rv::stack_size &f"],
] as const;
const all = [1, -2, 7, 42];
type Example = [string, number[], number | "zero" | "overflow"];
const examples: Example[] = [
    ["42", [], 42],
    ["x", [-2147483648], -2147483648],
    ["x1", [2147483647, -2147483648], -2147483648],
    ["x2", [-1, 3, -11], -11],
    ["x3", all, 42],
    ["x2", all, 7],
    ["x1", all, -2],
    ["x0", all, 1],
    ["7", all, 7],
    ["x1 x0 -", [2147483647, -2147483648], 1],
    ["x0 x1 + x2 - x1 +", [9, -3, 7], -4],
    ["x3 x1 - x2 x0 - +", [1, 2, 3, 42], 42],
    ["x3 x1 - x2 x0 - +", [2147483647, -2147483648, 0, -14], -13],
    ["x2 x3 < x1 x0 select x3 + x2 -", all, 33],
    ["x2 x3 < x1 x0 select x3 + x2 -", [4, -5, 16, 3], -9],
    ["x3 x1 / x2 + x1 - x0 + x3 -", all, -53],
    ["x1 x0 % x2 + x3 -", [-1, -2147483648, 22, -20], 42],
    ["x1 x0 / x2 + x3 -", [0, -7, 8, 9], "zero"],
    ["x1 x0 / x2 + x3 -", [-1, -2147483648, 8, 9], "overflow"],
    ["x2 x3 * x1 + x0 -", [42, 84, 2147483647, 2], 40],
    ["x3" + " 0 +".repeat(65) + " x1 - x0 + x2 -", all, 38],
];

const harness = String.raw`#entry main
#target core
#no_prelude
#import "compiler/ir/model" as { IrSignature }
#import "../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/verify" as ir
#import "compiler/ir/binary" as cache
#import "compiler/ir/interpreter" as interpreter
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "compiler/backend/arm/thumb" as thumb
#import "compiler/backend/arm/aarch64" as arm
#import "compiler/backend/wasm" as wasm
#import "compiler/backend/riscv" as rv
#import "compiler/backend/riscv" as { RiscvTarget }
#import "compiler/backend/x86" as x
#import "compiler/backend/x86" as { X86Target }
#import "compiler/backend/object" as object
#import "compiler/backend/object" as { ObjectTarget, ArmElf }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *

#extern "test" "read" fn read %impure fn i32 i32
#extern "test" "begin" fn begin %impure fn i32 impure fn i32 unit
#extern "test" "capture" fn capture %impure fn i32 unit
#extern "test" "stopped" fn stopped %impure fn i32 impure fn i32 i32

fn send %impure fn ByteBuf impure fn i32 unit \code\frame:
    let n io_bytebuf_len &code
    begin n frame
    let mut i 0
    while lt i n:
        do:
            capture unwrap io_bytebuf_byte_at &code i
            set i add i 1
    io_bytebuf_free code

fn main %impure fn i32 impure fn i32 impure fn i32 i32 \which\count\base:
    let source match which:
${examples.map(([src], index) => `        ${index}: ${JSON.stringify(src)}`).join("\n")}
        _:
            #intrinsic "unreachable" <> ()
    let initial unwrap_ok rpn::compile (IrSignature count) 17 source
    let packed unwrap_ok cache::encode &initial
    ir::free initial
    let f unwrap_ok cache::decode &packed
    io_bytebuf_free packed
    let mut args %Vec i32 unwrap_ok v::new
    let mut i 0
    while lt i count:
        do:
            set args unwrap_ok v::push args (read i)
            set i add i 1
    let result interpreter::evaluate &f &args
    v::free args
    send (unwrap_ok wasm::emit &f) (ir::arity &f)
${targets.map(([name, target, stack]) => {
    const call = `send (unwrap_ok object::emit &f ${target} "nepl_transform") (unwrap_ok ${stack})`;
    return name.endsWith("i") ? `    if eq base 1:\n        then: ${call}\n        else: unit` : "    " + call;
}).join("\n")}
    ir::free f
    match result:
        Result::Ok value: value
        Result::Err error:
            match error.kind:
                IrRuntimeErrorKind::DivisionByZero: stopped 1 error.index
                IrRuntimeErrorKind::Overflow: stopped 2 error.index
                _:
                    #intrinsic "unreachable" <> ()
`;

type Block = { bytes: Buffer; frame: number };
type Sample = { args: number[]; result: number; trap: number; wasm: Buffer; objects: Block[] };

function sample(module: WebAssembly.Module, index: number): Sample {
    const [source, args, expected] = examples[index];
    const base = !/[*%/]/.test(source);
    let offset = 0;
    const blocks: Block[] = [];
    const traps: number[][] = [];
    const { main } = new WebAssembly.Instance(module, {
        test: {
            read(i: number) { assert.ok(i >= 0 && i < args.length); return args[i]; },
            begin(n: number, frame: number) {
                if (blocks.length) assert.equal(offset, blocks[blocks.length - 1].bytes.length);
                assert.ok(n > 0 && n < 65536 && frame >= 0);
                blocks.push({ bytes: Buffer.alloc(n), frame });
                offset = 0;
            },
            capture(value: number) {
                const { bytes } = blocks[blocks.length - 1];
                assert.ok(offset < bytes.length && value >= 0 && value <= 255);
                bytes[offset++] = value;
            },
            stopped(reason: number, at: number) { traps.push([reason, at]); return 0; },
        },
    }).exports;
    assert.ok(typeof main === "function");
    let result: number;
    try {
        result = main(index, args.length, Number(base));
    } catch (error) {
        throw new Error(`例 ${index}、入力 ${args}、出力済み ${blocks.length}、式 ${source}`, { cause: error });
    }
    const trap = expected === "zero" ? 1 : expected === "overflow" ? 2 : 0;
    assert.equal(offset, blocks[blocks.length - 1].bytes.length);
    assert.equal(blocks.length, 1 + targets.length - (base ? 0 : 2), source);
    assert.equal(blocks[0].frame, args.length);
    assert.deepEqual(traps, trap ? [[trap, 2]] : [], source);
    if (!trap) assert.equal(result, expected, source);
    return { args, result, trap, wasm: blocks[0].bytes, objects: blocks.slice(1) };
}

let runs: Sample[] | undefined;
function generate() {
    if (!runs) {
        const module = compile(harness, files);
        runs = examples.map((_, i) => sample(module, i));
    }
    return runs;
}

// .text は ELF の先頭の実セクション、COFF の唯一のセクションである。
function text(name: string, file: Buffer) {
    let start: number, size: number;
    if (name === "windows") {
        assert.equal(file.readUInt16LE(0), 0x8664);
        start = file.readUInt32LE(40);
        size = file.readUInt32LE(36);
    } else if (file[4] === 2) {
        const at = Number(file.readBigUInt64LE(40)) + file.readUInt16LE(58);
        start = Number(file.readBigUInt64LE(at + 24));
        size = Number(file.readBigUInt64LE(at + 32));
    } else {
        assert.equal(file[4], 1);
        const at = file.readUInt32LE(32) + file.readUInt16LE(46);
        start = file.readUInt32LE(at + 16);
        size = file.readUInt32LE(at + 20);
    }
    assert.ok(size > 0 && start + size <= file.length);
    return file.subarray(start, start + size);
}

test("0～4 引数の関数を復元し、Wasm の個数、値、停止条件と各オブジェクトを検査する", () => {
    for (const { args, result, trap, wasm, objects } of generate()) {
        const bytes = Uint8Array.from(wasm);
        assert.ok(WebAssembly.validate(bytes));
        const module = new WebAssembly.Module(bytes);
        assert.deepEqual(WebAssembly.Module.imports(module), []);
        const { main } = new WebAssembly.Instance(module).exports;
        assert.ok(typeof main === "function");
        assert.equal(main.length, args.length);
        if (trap) assert.throws(() => main(...args), WebAssembly.RuntimeError);
        else assert.equal(main(...args), result);
        for (const [index, block] of objects.entries()) {
            const target = targets[index][0];
            const code = text(target, block.bytes);
            if (target === "windows") assert.equal(block.frame, 0);
            if (target === "thumb") assert.equal(block.frame % 8, 0);
            assert.ok(code.length > 0);
        }
    }
});

test("各 ABI の引数と再参照を 2 箇所の配置で実行し、戻り値、停止、スタック、保存レジスタを照合する", t => {
    if (process.env.NEPL_ARGUMENTS_EMULATE !== "1") {
        t.skip("Python の unicorn を用意し、NEPL_ARGUMENTS_EMULATE=1 で実行する");
        return;
    }
    const python = process.env.NEPL_PYTHON ?? "python";
    const probe = spawnSync(python, ["-B", "-c", "import unicorn"], { encoding: "utf8" });
    if ((probe.error && "code" in probe.error && probe.error.code === "ENOENT") || /(?:ImportError|ModuleNotFoundError)/.test(probe.stderr)) {
        t.skip("NEPL_PYTHON に Python のパスを指定し、unicorn==2.1.4 を導入する");
        return;
    }
    assert.equal(probe.status, 0, String(probe.error ?? probe.stderr));
    const records: Buffer[] = [];
    for (const { args, result, trap, objects } of generate()) {
        for (const [index, {bytes, frame}] of objects.entries()) {
            const name = targets[index][0];
            const code = text(name, bytes);
            const header = Buffer.alloc(28 + 4 * args.length);
            header.write(name, 0, "ascii");
            header.writeUInt32LE(code.length, 8);
            header.writeUInt32LE(frame, 12);
            header.writeUInt32LE(args.length, 16);
            header.writeInt32LE(result, 20);
            header.writeUInt32LE(trap, 24);
            args.forEach((value, i) => header.writeInt32LE(value, 28 + i * 4));
            records.push(header, code);
        }
    }
    const check = path.resolve(__dirname, "../tests/compiler/arguments_emulator.py");
    const run = spawnSync(python, ["-X", "utf8", "-B", check], {input: Buffer.concat(records), encoding: "utf8"});
    assert.equal(run.status, 0, String(run.error ?? run.stderr));
    assert.equal(Number(run.stdout.trim()), records.length);
    t.diagnostic(`${records.length / 2} 個のオブジェクトを各 2 箇所で実行した`);
});

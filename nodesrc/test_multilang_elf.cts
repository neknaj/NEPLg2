#!/usr/bin/env node
// ELF の構造と機械語を照合する。C とリンクする検査は明示的に選択する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { spawnSync }: typeof import("node:child_process") = require("node:child_process");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { checkWriteFailures }: import("./byte_builder_probe.cts").ByteBuilderProbe = require("./byte_builder_probe.cts");

const { compilerSources, rpnSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const files = { ...compilerSources(), ...rpnSources() };

const targets = [
    ["i386", 32, 3, "ObjectTarget::I386Elf", "x::emit function X86Target::I386SysV"],
    ["amd64", 64, 62, "ObjectTarget::AMD64Elf", "x::emit function X86Target::AMD64SysV"],
    ["thumb", 32, 40, "ArmElf::CortexM33", "thumb::emit function"],
    ["aarch64", 64, 183, "ArmElf::Aarch64", "arm::emit function"],
    ["rv32i", 32, 243, "RiscvTarget::RV32I", "rv::emit function RiscvTarget::RV32I"],
    ["rv32im", 32, 243, "RiscvTarget::RV32IM", "rv::emit function RiscvTarget::RV32IM"],
    ["rv64i", 64, 243, "RiscvTarget::RV64I", "rv::emit function RiscvTarget::RV64I"],
    ["rv64im", 64, 243, "RiscvTarget::RV64IM", "rv::emit function RiscvTarget::RV64IM"],
] as const;
type Target = typeof targets[number];
const harness = String.raw`#entry main
#target core
#no_prelude
#import "../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/verify" as ir
#import "compiler/backend/arm/thumb" as thumb
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/ir/interpreter" as interpreter
#import "core/option" as *
#import "compiler/backend/arm/aarch64" as arm
#import "compiler/backend/riscv" as rv
#import "compiler/backend/riscv" as { RiscvTarget }
#import "compiler/backend/x86" as x
#import "compiler/backend/x86" as { X86Target }
#import "compiler/backend/object" as object
#import "compiler/backend/object" as { ObjectTarget, ArmElf, ObjectError }
#import "compiler/backend/riscv" as { RiscvError }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/result" as *

#extern "test" "begin" fn begin %impure fn i32 unit
#extern "test" "capture" fn capture %impure fn i32 unit

fn send %impure fn ByteBuf unit \code:
    let n io_bytebuf_len &code
    begin n
    let mut i 0
    while lt i n:
        do:
            capture unwrap io_bytebuf_byte_at &code i
            set i add i 1
    io_bytebuf_free code

fn machine %fn &IrFunction fn i32 ByteBuf \function\target:
    match target:
${targets.map((t, i) => `        ${i}: unwrap_ok ${t[4]}`).join("\n")}
        _:
            #intrinsic "unreachable" <> ()

fn generate %fn &IrFunction fn i32 fn str Result ByteBuf ObjectError \function\target\name:
    match target:
${targets.map((t, i) => `        ${i}: object::emit function ${t[3]} name`).join("\n")}
        _:
            #intrinsic "unreachable" <> ()

fn main %impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32 \target\example\argument\key:
    let source match example:
        0: "x 1 +"
        1: "x 3 * 1 +"
        2: "x"
        _: "x 0 < x 7 select"
    let name match key:
        0: "nepl_transform"
        1: "a"
        2: "bad-name"
        _: ""
    let function unwrap_ok rpn::compile 17 source
    let value match generate &function target name:
        Result::Err fail:
            match fail:
                ObjectError::EmptyName: -1
                ObjectError::InvalidName index: sub 0 (add 10 index)
                ObjectError::Riscv error:
                    match error:
                        RiscvError::RequiresM op:
                            add (mul 10000 op.span.file_id) add (mul 1000 op.index) add (mul 10 op.span.start) op.span.end
                        _:
                            #intrinsic "unreachable" <> ()
                _:
                    #intrinsic "unreachable" <> ()
        Result::Ok bytes:
            send bytes
            send (machine &function target)
            unwrap_ok interpreter::evaluate &function argument
    ir::free function
    value
`;

let moduleUnderTest: WebAssembly.Module | undefined;
function generate(target: Target, example: number, argument: number, key = 0) {
    moduleUnderTest ??= compile(harness, files);
    let offset = 0;
    const blocks: Buffer[] = [];
    const instance = new WebAssembly.Instance(moduleUnderTest, {
        test: {
            begin(size: number) {
                if (blocks.length > 0) assert.equal(offset, blocks[blocks.length - 1].length);
                assert.ok(size > 0 && size <= 65536);
                blocks.push(Buffer.alloc(size));
                offset = 0;
            },
            capture(value: number) {
                const bytes = blocks[blocks.length - 1];
                assert.ok(value >= 0 && value <= 255 && offset < bytes.length);
                bytes[offset++] = value;
            },
        },
    });
    const main = instance.exports.main;
    assert.ok(typeof main === "function");
    const result: number = main(targets.indexOf(target), example, argument, key);
    if (blocks.length > 0) {
        assert.equal(blocks.length, 2);
        assert.equal(offset, blocks[1].length);
    }
    return { result, blocks };
}

function inspect(target: Target, name: string, [file, machineCode]: Buffer[]) {
    const [cpu, bits, machine] = target;
    const wide = bits === 64;
    const rv = machine === 243;
    const arm = machine === 40;
    const attr = arm || rv;
    const mapped = attr || machine === 183;
    const header = wide ? 64 : 52;
    const sh = wide ? 64 : 40;
    const record = wide ? 24 : 16;
    const width = bits / 8;
    const count = attr ? 7 : 6;
    const alignment = mapped ? 4 : 16;
    const addr = (at: number) => wide ? Number(file.readBigUInt64LE(at)) : file.readUInt32LE(at);
    assert.deepEqual(file.subarray(0, 7), Buffer.from([0x7f, 69, 76, 70, wide ? 2 : 1, 1, 1]));
    assert.equal(file.readUInt16LE(16), 1);
    assert.equal(file.readUInt16LE(18), machine);
    assert.equal(file.readUInt32LE(20), 1);
    assert.equal(addr(24), 0);
    assert.equal(addr(24 + width), 0);
    assert.equal(addr(24 + 2 * width), header);
    assert.equal(file.readUInt32LE(header - 16), arm ? 0x05000000 : 0);
    assert.equal(file.readUInt16LE(header - 12), header);
    assert.equal(file.readUInt32LE(header - 10), 0);
    assert.equal(file.readUInt16LE(header - 6), sh);
    assert.equal(file.readUInt16LE(header - 4), count);
    assert.equal(file.readUInt16LE(header - 2), 5);
    assert.deepEqual(file.subarray(header, header + sh), Buffer.alloc(sh));

    function section(index: number) {
        const at = header + index * sh;
        const offset = addr(at + 8 + 2 * width);
        const length = addr(at + 8 + 3 * width);
        assert.ok(offset >= header + sh * count && offset + length <= file.length);
        assert.equal(addr(at + 8 + width), 0);
        return {
            name: file.readUInt32LE(at), type: file.readUInt32LE(at + 4), flags: addr(at + 8),
            link: file.readUInt32LE(at + 8 + 4 * width), info: file.readUInt32LE(at + 12 + 4 * width),
            align: addr(at + 16 + 4 * width), entry: addr(at + 16 + 5 * width),
            data: file.subarray(offset, offset + length), offset,
        };
    }
    const [text, stack, symbols, names, keys] = [1, 2, 3, 4, 5].map(section);
    assert.deepEqual([text.type, text.flags, text.align, text.offset % alignment], [1, 6, alignment, 0]);
    assert.deepEqual(text.data, machineCode);
    assert.deepEqual([stack.type, stack.flags, stack.data.length], [1, 0, 0]);
    assert.deepEqual([symbols.type, symbols.flags, symbols.link, symbols.info, symbols.align, symbols.entry],
                     [2, 0, 4, mapped ? 2 : 1, width, record]);
    assert.deepEqual([names.type, keys.type], [3, 3]);
    assert.equal(symbols.offset, header + count * sh);
    assert.ok(symbols.offset + symbols.data.length <= text.offset);
    assert.equal(text.offset + text.data.length, names.offset);
    assert.equal(names.offset + names.data.length, keys.offset);
    assert.equal(symbols.data.length, record * (mapped ? 3 : 2));
    assert.deepEqual(symbols.data.subarray(0, record), Buffer.alloc(record));
    const mapping = arm ? "$t" : "$x";
    assert.equal(names.data.toString("latin1"), "\0" + name + "\0" + (mapped ? mapping + "\0" : ""));

    function symbol(index: number, label: string, info: number, value: number, size: number) {
        const at = record * index;
        const start = symbols.data.readUInt32LE(at);
        assert.equal(names.data.toString("latin1", start, names.data.indexOf(0, start)), label);
        assert.equal(symbols.data.readUInt32LE(at + (wide ? 4 : 12)), 0x10000 | info);
        assert.equal(addr(symbols.offset + at + width), value);
        assert.equal(addr(symbols.offset + at + 2 * width), size);
    }
    if (mapped) symbol(1, mapping, 0, 0, 0);
    symbol(symbols.info, name, 0x12, arm ? 1 : 0, machineCode.length);
    const labels = [".text", ".note.GNU-stack", ".symtab", ".strtab", ".shstrtab"];
    if (attr) labels.push(arm ? ".ARM.attributes" : ".riscv.attributes");
    assert.equal(keys.data.toString("latin1"), "\0" + labels.join("\0") + "\0");
    for (const [i, key] of labels.entries()) {
        const start = section(i + 1).name;
        assert.equal(keys.data.toString("latin1", start, keys.data.indexOf(0, start)), key);
    }
    if (attr) {
        const vendor = section(6);
        const data = vendor.data;
        assert.deepEqual([vendor.type, vendor.flags, vendor.align], [0x70000003, 0, 1]);
        assert.equal(vendor.offset, keys.offset + keys.data.length);
        assert.equal(vendor.offset + data.length, file.length);
        assert.equal(data[0], 65);
        assert.equal(data.readUInt32LE(1), data.length - 1);
        assert.equal(data.toString("latin1", 5, 11), arm ? "aeabi\0" : "riscv\0");
        assert.equal(data[11], 1);
        assert.equal(data.readUInt32LE(12), data.length - 11);
        if (arm) {
            assert.deepEqual(data.subarray(16), Buffer.from([6, 17, 7, 77, 8, 0, 9, 3, 24, 1, 25, 1]));
        } else {
            assert.deepEqual(data.subarray(16, 19), Buffer.from([4, 16, 5]));
            const extension = cpu.endsWith("m") ? "_m2p0_zmmul1p0" : "";
            assert.equal(data.toString("latin1", 19), "rv" + bits + "i2p1" + extension + "\0");
        }
    } else {
        assert.equal(keys.offset + keys.data.length, file.length);
    }
}

for (const target of targets) {
    test(`${target[0]} の ELF ヘッダ、属性、機械語、局所シンボル、外部シンボルを照合する`, () => {
        const example = target[0].endsWith("i") ? 0 : 1;
        const standard = generate(target, example, 7);
        assert.equal(standard.result, example === 0 ? 8 : 22);
        inspect(target, "nepl_transform", standard.blocks);
        const short = generate(target, 2, -42, 1);
        assert.equal(short.result, -42);
        inspect(target, "a", short.blocks);
        assert.deepEqual(generate(target, example, 7), standard);
        assert.deepEqual(generate(target, example, 7, 2), {result: -13, blocks: []});
        assert.deepEqual(generate(target, example, 7, 3), {result: -1, blocks: []});
    });
}

test("M 拡張を指定しないときは、乗算の添字と元のソースの位置を保持して出力を中止する", () => {
    for (const target of targets.filter(t => t[0].endsWith("i"))) {
        // ファイル 17 の命令 2、バイト範囲 [4, 5)。
        assert.deepEqual(generate(target, 1, 7), {result: 172045, blocks: []});
        assert.equal(generate(target, 3, -42).result, -42);
    }
});

const retry = String.raw`#entry main
#target core
#no_prelude
#import "../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/backend/object" as object
#import "compiler/backend/object" as { ArmElf, ObjectError }
#import "compiler/backend/riscv" as { RiscvTarget }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/result" as *

fn attempt %fn &IrFunction fn i32 i32 \function\mode:
    let result if eq mode 0:
        then: object::emit function ArmElf::CortexM33 "nepl_transform"
        else: object::emit function RiscvTarget::RV64IM "nepl_transform"
    match result:
        Result::Ok bytes:
            let size io_bytebuf_len &bytes
            io_bytebuf_free bytes
            size
        Result::Err error:
            match error:
                ObjectError::Buffer kind:
                    match kind:
                        StdErrorKind::InvalidOperation: -1
                        _: -2
                ObjectError::LengthMismatch: -3
                _: -4

fn main %impure fn i32 i32 \mode:
    let function unwrap_ok rpn::compile 0 "x"
    let first attempt &function mode
    let second attempt &function mode
    ir::free function
    if eq second (if eq mode 0 494 716) first -5
`;

test("Arm と RISC-V の属性の書き込み失敗と長さの不一致を検出し、領域を解放して再試行する", () => {
    // .ARM.attributes は 466 から 28 バイト、.riscv.attributes は 674 から 42 バイトである。
    for (const [target, offsets] of [[0, [466, 467, 476, 477, 482, 493]],
                                     [1, [674, 675, 684, 685, 690, 692, 715]]] as const) {
        checkWriteFailures(retry, files, target, offsets, { invalidOperation: -1, lengthMismatch: -3 });
    }
});

test("各 ELF を Clang の C とリンクし、呼び出し前後の ABI と参照実行器の戻り値を照合する", t => {
    if (process.env.NEPL_ELF_LINK !== "1") {
        t.skip("Clang、ld.lld、Python の unicorn と pyelftools を用意し、NEPL_ELF_LINK=1 で実行する");
        return;
    }
    const python = process.env.NEPL_PYTHON ?? "python";
    const probe = spawnSync(python, ["-X", "utf8", "-B", "-c", String.raw`
import os, shutil
import unicorn, elftools
for key, default in [("NEPL_CLANG", "clang"), ("NEPL_LD_LLD", "ld.lld.exe" if os.name == "nt" else "ld.lld")]:
    if not shutil.which(os.environ.get(key, default)): print(default)
`], {encoding: "utf8"});
    if ((probe.error && "code" in probe.error && probe.error.code === "ENOENT") || /(?:ImportError|ModuleNotFoundError)/.test(probe.stderr)) {
        t.skip("NEPL_PYTHON に Python のパスを指定し、unicorn==2.1.4 と pyelftools を導入する");
        return;
    }
    assert.equal(probe.status, 0, String(probe.error ?? probe.stderr));
    if (probe.stdout.trim()) {
        t.skip("次のツールが見つからない " + probe.stdout.trim().split(/\s+/).join("、"));
        return;
    }
    const records: Buffer[] = [];
    const values = [-2147483648, -32768, -1, 0, 7, 32767, 2147483647];
    for (const target of targets) {
        const name = target[0];
        const mode = name.endsWith("i") ? 0 : 1;
        const runs = values.map(argument => generate(target, mode, argument));
        const object = runs[0].blocks[0];
        const header = Buffer.alloc(16);
        header.write(name, 0, "ascii");
        header.writeUInt32LE(runs.length, 8);
        header.writeUInt32LE(object.length, 12);
        records.push(header, object);
        for (const [index, run] of runs.entries()) {
            assert.deepEqual(run.blocks[0], object);
            const pair = Buffer.alloc(8);
            pair.writeInt32LE(values[index], 0);
            pair.writeInt32LE(run.result, 4);
            records.push(pair);
        }
    }
    const check = path.resolve(__dirname, "../tests/compiler/elf_link.py");
    const result = spawnSync(python, ["-X", "utf8", "-B", check], {input: Buffer.concat(records), encoding: "utf8"});
    assert.equal(result.status, 0, String(result.error ?? result.stderr));
    assert.deepEqual(result.stdout.trim().split(/\r?\n/), targets.map(([name]) => `${name} ${values.length * 2}`));
    t.diagnostic(`${targets.length} 対象で ${values.length} 入力を 2 箇所に配置し、合計 ${values.length * targets.length * 2} 回実行した`);
});

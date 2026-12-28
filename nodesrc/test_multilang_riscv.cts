#!/usr/bin/env node
// 同じ検証済み関数を RISC-V 生成器と参照実行器へ渡す。エミュレータの起動は明示的に選ぶ。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { spawnSync }: typeof import("node:child_process") = require("node:child_process");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { checkWriteFailures }: import("./byte_builder_probe.cts").ByteBuilderProbe = require("./byte_builder_probe.cts");

const { compilerSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const sources = compilerSources("alloc/io/endian/little");

type Program = import("./ir_fixture.cts").Program;
type Trap = import("./ir_fixture.cts").Trap;
const { commonImports, support, makeRunner, sequence, vectors, pack, branchCases, trapIndex }: import("./ir_fixture.cts").IrFixture = require("./ir_fixture.cts");
const imports = commonImports + String.raw`#import "compiler/backend/riscv" as rv
#import "compiler/backend/riscv" as { RiscvTarget, RiscvError }
`;

const targets = ["RV32I", "RV32IM", "RV64I", "RV64IM"] as const;
type Target = typeof targets[number];

const harness = imports + String.raw`#extern "test" "limit" fn limit %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32

${support}
fn report %impure fn RiscvError i32 \error:
    match error:
        RiscvError::RequiresM info:
            let kind match info.kind:
                IrBinaryOp::Mul: 1
                IrBinaryOp::DivS: 2
                IrBinaryOp::RemS: 3
                _:
                    #intrinsic "unreachable"
            limit kind info.index info.span.file_id info.span.start info.span.end
        _:
            #intrinsic "unreachable"

fn inspect %impure fn &IrFunction impure fn i32 impure fn RiscvTarget i32 \function\argument\target:
    stack unwrap_ok rv::stack_size function
    match rv::emit function target:
        Result::Err error: report error
        Result::Ok code: reference function argument code

fn main %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32 \which\literal\argument\count\mode:
    let target match mode:
${targets.map((name, i) => `        ${i}: RiscvTarget::${name}`).join("\n")}
        _:
            #intrinsic "unreachable"
    let function build which literal count
    let value inspect &function argument target
    ir::free function
    value
`;

const execute = makeRunner(harness, sources);

function forTarget(target: Target) {
    return function sample(name: Program, literal: number, argument: number, expected: number | Trap, count = 0) {
        const run = execute(name, literal, argument, count, targets.indexOf(target));
        const frames = {
            identity: 0, constant: 0, add: 16, sub: 16, mul: 16, div: 16, rem: 16, eq: 16, min: 16,
            repeat: 16, eager: 16, transform: 16, chain: 16,
            guarded: 32, nested: 32, trapped: 16, longArm: 16,
            slots: Math.ceil(count / 4) * 16, wide: Math.ceil((count + 1) / 4) * 16,
        };
        const frame = frames[name];
        assert.deepEqual(run.limits, []);
        assert.deepEqual(run.stacks, [frame]);
        assert.deepEqual(run.traps, typeof expected === "number" ? [] : [[expected, trapIndex(name, expected)]]);
        if (typeof expected === "number") assert.equal(run.result, expected);
        assert.equal(run.code.length % 4, 0);
        assert.equal(run.code.readUInt32LE(run.code.length - 4), 0x8067);
        if (!target.endsWith("M")) {
            for (const op of words(run.code)) {
                // M 拡張の R 形式は funct7 が 1 の OP または OP-32 である。
                if ([0x33, 0x3b].includes(op & 127)) assert.notEqual(op >>> 25, 1);
            }
        }
        return { ...run, frame, argument };
    };
}

function words(code: Buffer) {
    return Array.from({ length: code.length / 4 }, (_, i) => code.readUInt32LE(i * 4));
}

// 各命令の期待値は圧縮命令とリンク時の緩和を無効にした RV32IM、RV64IM のアセンブル結果と照合した。
test("条件分岐は選んだ側の値か実行時エラーを返す", () => {
    const cases = branchCases(forTarget("RV64IM"));
    const code = words(cases[0].code);
    assert.deepEqual(code.slice(10, 13), [0x00029663, 0x00000317, 0x02030067]);
    assert.deepEqual(code.slice(17, 19), [0x00000317, 0x04c30067]);
    assert.equal(code[11 + (code[12] >> 22)], 0x05400293);
    assert.equal(code[17 + (code[18] >> 22)], 0x00012503);
    // 下位 12 ビットの符号を補うため AUIPC の即値を 1 増やす。
    assert.deepEqual(words(cases[8].code).slice(11, 13), [0x00001317, 0xc4830067]);
    for (const target of ["RV32I", "RV64I"] as const) {
        const base = forTarget(target);
        base("nested", -7, -7, 42);
        base("longArm", 0x12345678, 1, -7, 260);
    }
});

test("定数の符号、下位 12 ビットの境界、RV64 の ADDIW と RET を確かめる", () => {
    for (const target of targets) {
        const sample = forTarget(target);
        const w = target.startsWith("RV64") ? 8 : 0;
        assert.deepEqual(words(sample("identity", 0, -1, -1).code), [0x8067]);
        for (const [n, body] of [
            [0, [0x00000513]], [-1, [0xfff00513]], [-2048, [0x80000513]], [2047, [0x7ff00513]],
            [2048, [0x00001537, 0x80050513 + w]], [-2049, [0xfffff537, 0x7ff50513 + w]],
            [4096, [0x00001537]], [-4096, [0xfffff537]], [0x12345678, [0x12345537, 0x67850513 + w]],
            [-2147483648, [0x80000537]], [2147483647, [0x80000537, 0xfff50513 + w]],
        ] as const) assert.deepEqual(words(sample("constant", n, 9, n).code), [...body, 0x8067]);
    }
});

test("M 拡張がない対象では必要な演算の種類、命令の添字とソース位置を返す", () => {
    for (const target of ["RV32I", "RV64I"] as const) {
        for (const [name, kind] of [["mul", 1], ["div", 2], ["rem", 3], ["eager", 2]] as const) {
            const run = execute(name, 0, 42, 0, targets.indexOf(target));
            assert.deepEqual(run.limits, [[kind, 2, 3, 2, 3]]);
            assert.deepEqual(run.stacks, [16]);
            assert.equal(run.code.length, 0);
            assert.deepEqual(run.traps, []);
        }
        const base = forTarget(target);
        const extended = forTarget(target === "RV32I" ? "RV32IM" : "RV64IM");
        for (const [name, expected] of [["add", 7], ["sub", 3], ["eq", 0], ["min", 2]] as const) {
            const code = base(name, 2, 5, expected).code;
            assert.deepEqual(code, extended(name, 2, 5, expected).code);
        }
    }
});

test("加減乗、除数と商の検査、剰余を RV32 と RV64 の命令符号で照合する", () => {
    const start = [0xff010113, 0x00a12023, 0x00200293, 0x00512223, 0x00012283, 0x00412303];
    const end = [0x00512423, 0x00812503, 0x01010113, 0x8067];
    const zero = [0x00031663, 0x00100393, 0x00100073];
    const overflow = [0x00130393, 0x00039a63, 0x800003b7, 0x00729663, 0x00200393, 0x00100073];
    for (const target of ["RV32IM", "RV64IM"] as const) {
        const sample = forTarget(target);
        const w = target === "RV64IM" ? 8 : 0;
        for (const [name, expected, body] of [
            ["add", -5, [0x006282b3 + w]], ["sub", -9, [0x406282b3 + w]], ["mul", -14, [0x026282b3 + w]],
            ["div", -3, [...zero, ...overflow, 0x0262c2b3 + w]], ["rem", -1, [...zero, 0x0262e2b3 + w]],
        ] as const) assert.deepEqual(words(sample(name, 2, -7, expected).code), [...start, ...body, ...end]);
        assert.deepEqual(words(sample("eq", 2, 2, 1).code).slice(6, 8), [0x0062c2b3, 0x0012b293]);
        const selected = words(sample("min", 2, 1, 1).code);
        assert.equal(selected[6], 0x0062a2b3);
        assert.deepEqual(selected.slice(11, 13), [0x00029463, 0x00038313]);
    }
});

test("2048 バイト前後の SP の変更、遠いスロットの読み書き、長い式での再利用を調べる", () => {
    for (const target of ["RV32I", "RV64I"] as const) {
        const sample = forTarget(target);
        const w = target === "RV64I" ? 8 : 0;
        for (const [count, reserve, store, restore] of [
            [508, [0x81010113], [0x7e512623], 0x7f010113],
            [512, [0x00001eb7, 0x800e8e93 + w, 0x41d10133], [0x7e512e23], 0x01d10133],
            [513, [0x00001eb7, 0x810e8e93 + w, 0x41d10133],
                [0x00001e37, 0x800e0e13 + w, 0x01c10e33, 0x005e2023], 0x01d10133],
        ] as const) {
            const ops = words(sample("slots", 42, 3, 42, count).code);
            assert.deepEqual(ops.slice(0, reserve.length), reserve);
            assert.deepEqual(ops.slice(-store.length - 3), [...store, 0x00012503, restore, 0x8067]);
        }
        const wide = words(sample("wide", 1, 2, 1, 513).code);
        assert.ok(wide.includes(0x000e2283));
        assert.ok(wide.includes(0x000e2303));
        assert.ok(wide.includes(0x000e2383));
        assert.equal(sequence(sample, 2048).code.length, 32764);
    }
});

test("RV32 と RV64 で参照実行器の結果、停止理由、スタックとレジスタを照合する", t => {
    if (process.env.NEPL_RISCV_EMULATE !== "1") {
        t.skip("Python に unicorn==2.1.4 を導入し、NEPL_RISCV_EMULATE=1 を指定して再実行する");
        return;
    }
    const python = process.env.NEPL_PYTHON ?? "python";
    const probe = spawnSync(python, ["-X", "utf8", "-c", "from unicorn import UC_MODE_RISCV32, UC_MODE_RISCV64"],
                            { encoding: "utf8" });
    if ((probe.error && "code" in probe.error && probe.error.code === "ENOENT") || /(?:ImportError|ModuleNotFoundError)/.test(probe.stderr)) {
        t.skip("NEPL_PYTHON に Python のパスを指定し、unicorn==2.1.4 を導入する");
        return;
    }
    assert.equal(probe.status, 0, String(probe.error ?? probe.stderr));
    const file = path.resolve(__dirname, "../tests/compiler/riscv_emulator.py");
    for (const width of [32, 64] as const) {
        const sample = forTarget(width === 32 ? "RV32IM" : "RV64IM");
        const base = forTarget(width === 32 ? "RV32I" : "RV64I");
        const cases = vectors(sample);
        cases.push(base("nested", -7, -7, 42), base("nested", -7, 19, 19),
                   base("longArm", 0x12345678, 0, 0x12345678, 260), base("longArm", 0x12345678, 1, -7, 260));
        for (const count of [508, 512, 513, 1025, 2048]) {
            cases.push(base("slots", 42, -1, 42, count));
            cases.push(base("wide", -1, -2, -2, count), base("wide", -1, 0, -1, count));
        }
        for (const n of [-4096, -2049, -2048, 2047, 2048, 0x7ffff7ff, 0x7ffff800]) {
            cases.push(base("constant", n, 133, n), base("add", n, -7, (n - 7) | 0));
        }
        const result = spawnSync(python, ["-X", "utf8", file, String(width)],
                                 {input: Buffer.concat(cases.map(pack)), encoding: "utf8"});
        assert.equal(result.status, 0, String(result.error ?? result.stderr));
        const runs = Number(result.stdout.trim());
        assert.equal(runs, cases.length * 2);
        const maxCode = Math.max(...cases.map(one => one.code.length));
        const maxStack = Math.max(...cases.map(one => one.frame));
        const zero = cases.filter(one => one.traps.some(([kind]) => kind === "zero")).length * 2;
        const overflow = cases.filter(one => one.traps.some(([kind]) => kind === "overflow")).length * 2;
        t.diagnostic(`RV${width}、${cases.length} 入力、2 配置、${runs} 回。正常復帰 ${runs - zero - overflow} 回、0 除算 ${zero} 回、商の範囲外 ${overflow} 回`);
        t.diagnostic(`検査した最大コード ${maxCode} バイト、最大スタック ${maxStack} バイト`);
    }
});

// 出力の確保や更新が失敗した後も、同じ入力からもう一度生成できることを調べる。
const twice = imports + String.raw`
fn unavailable %fn &IrFunction bool \function:
    match rv::emit function RiscvTarget::RV64I:
        Result::Ok bytes:
            free bytes
            false
        Result::Err reason:
            match reason:
                RiscvError::RequiresM _: true
                _: false

fn attempt %fn &IrFunction i32 \function:
    match rv::emit function RiscvTarget::RV64IM:
        Result::Ok code:
            let size len &code
            free code
            size
        Result::Err error:
            match error:
                RiscvError::Buffer kind:
                    match kind:
                        StdErrorKind::OutOfMemory: -1
                        StdErrorKind::InvalidOperation: -2
                        _: -3
                RiscvError::LengthMismatch: -4
                _: -5

fn main %impure fn i32 i32 \literal:
    let at IrSpan 1 2 3
    let code %Vec IrInstruction unwrap_ok v::with_capacity 4
    let code unwrap_ok v::push code IrInstruction IrOp::Input 0 at
    let code unwrap_ok v::push code IrInstruction IrOp::Const literal at
    let pair IrBinary IrBinaryOp::Mul IrValueId 0 IrValueId 1
    let code unwrap_ok v::push code IrInstruction IrOp::Binary pair at
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 2 at
    let function unwrap_ok ir::verify code
    let denied unavailable &function
    let first attempt &function
    let second attempt &function
    ir::free function
    if denied if eq second 48 first -6 -7
`;

test("外部関数なしでも生成でき、確保に失敗した後は同じ関数を再利用できる", () => {
    const plain = compile(twice, sources);
    assert.deepEqual(WebAssembly.Module.imports(plain), []);
    const { main } = new WebAssembly.Instance(plain, {}).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(0x12345678), 48);
    const traced = compile(twice, { ...sources, ...allocatorFiles() });
    const ok = observe(traced, 0x12345678);
    assert.equal(ok.result, 48);
    assert.deepEqual(ok.requests.slice(-2), [48, 48]);
    assert.equal(ok.requests.filter(n => n === 48).length, 2);
    assert.equal(ok.live.size, 0);
    const failed = observe(traced, 0x12345678, ok.requests.length - 1);
    assert.equal(failed.result, -1);
    assert.deepEqual(failed.requests, ok.requests);
    assert.equal(failed.live.size, 0);
});

test("全 48 バイトの各位置で追加失敗と長さの不一致を検出し、途中のバッファを解放する", () => {
    checkWriteFailures(twice, sources, 0x12345678, Array.from({ length: 48 }, (_, i) => i), {
        invalidOperation: -2, lengthMismatch: -4,
    });
});

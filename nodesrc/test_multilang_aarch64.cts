#!/usr/bin/env node
// 同じ検証済み関数を AArch64 生成器と参照実行器へ渡す。エミュレータの起動は明示的に選ぶ。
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
const imports = commonImports + String.raw`#import "compiler/backend/arm/aarch64" as arm
#import "compiler/backend/arm/aarch64" as { Aarch64Error }
`;

const harness = imports + String.raw`
${support}
fn inspect %impure fn &IrFunction impure fn i32 i32 \function\argument:
    stack unwrap_ok arm::stack_size function
    let code unwrap_ok arm::emit function
    reference function argument code

fn main %impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32 \which\literal\argument\count:
    let function build which literal count
    let value inspect &function argument
    ir::free function
    value
`;

const execute = makeRunner(harness, sources);

function sample(name: Program, literal: number, argument: number, expected: number | Trap, count = 0) {
    const run = execute(name, literal, argument, count);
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
    assert.equal(run.code.readUInt32LE(run.code.length - 4), 0xd65f03c0);
    return { ...run, frame, argument };
}

function words(code: Buffer) {
    return Array.from({ length: code.length / 4 }, (_, i) => code.readUInt32LE(i * 4));
}

// 期待値は A64 のアセンブル結果と照合した命令語である。
test("条件分岐は選んだ側の値か実行時エラーを返す", () => {
    const cases = branchCases(sample);
    const code = words(cases[0].code);
    assert.deepEqual(code.slice(10, 12), [0x35000041, 0x14000006]);
    assert.equal(code[16], 0x14000010);
    assert.equal(code[11 + (code[11] & 0x03ffffff)], 0x52800a81);
    assert.equal(code[16 + (code[16] & 0x03ffffff)], 0xb94003e0);
    assert.equal(words(cases[8].code)[11], 0x14000310);
});

test("W0 からの直接返却と MOVZ、MOVN、MOVK の選択を調べる", () => {
    assert.deepEqual(words(sample("identity", 0, -1, -1).code), [0xd65f03c0]);
    for (const [n, body] of [
        [0, [0x52800000]], [65535, [0x529fffe0]], [65536, [0x52a00020]],
        [-1, [0x12800000]], [-43, [0x12800540]], [-65536, [0x129fffe0]],
        [-2147483648, [0x52b00000]], [2147483647, [0x12b00000]],
        [0x98761234 | 0, [0x52824680, 0x72b30ec0]],
    ] as const) assert.deepEqual(words(sample("constant", n, 9, n).code), [...body, 0xd65f03c0]);
});

test("加減乗と除算の停止条件、剰余の計算を命令語で照合する", () => {
    const start = [0xd10043ff, 0xb90003e0, 0x52800041, 0xb90007e1, 0xb94003e1, 0xb94007e2];
    const end = [0xb9000be1, 0xb9400be0, 0x910043ff, 0xd65f03c0];
    const zero = [0x35000042, 0xd4200020];
    const overflow = [0x3100045f, 0x54000081, 0x6b0103e3, 0x54000047, 0xd4200040];
    for (const [name, expected, body] of [
        ["add", -5, [0x0b020021]], ["sub", -9, [0x4b020021]], ["mul", -14, [0x1b027c21]],
        ["div", -3, [...zero, ...overflow, 0x1ac20c21]], ["rem", -1, [...zero, 0x1ac20c23, 0x1b028461]],
    ] as const) assert.deepEqual(words(sample(name, 2, -7, expected).code), [...start, ...body, ...end]);
});

test("等値と符号付き比較に CSET、評価済みの二つの値の選択に CSEL を使う", () => {
    assert.deepEqual(words(sample("eq", 2, 2, 1).code).slice(6, 8), [0x6b02003f, 0x1a9f17e1]);
    const selected = words(sample("min", 2, 1, 1).code);
    assert.deepEqual(selected.slice(6, 8), [0x6b02003f, 0x1a9fa7e1]);
    assert.deepEqual(selected.slice(12, 14), [0x7100003f, 0x1a831041]);
    const eager = words(sample("eager", 0, 42, "zero").code);
    assert.ok(eager.indexOf(0xd4200020) >= 0);
    assert.ok(eager.indexOf(0x1a831041) > eager.indexOf(0xd4200020));
});

test("4096 バイトごとの SP の変更と LDR、STR の即値の上限、遠い値の選択を調べる", () => {
    const page = [0xd14007ff, 0xb90003ff];
    for (const [count, reserve, store, restore] of [
        [1020, [0xd13fc3ff], [0xb90fefe1], [0x913fc3ff]],
        [1024, [0xd14007ff], [0xb90fffe1], [0x914007ff]],
        [1025, [...page, 0xd10043ff], [0xb91003e1], [0x914007ff, 0x910043ff]],
        [4096, [...page, ...page, ...page, 0xd14007ff], [0xb93fffe1], [0x914013ff]],
        [4097, [...page, ...page, ...page, ...page, 0xd10043ff], [0x52880004, 0xb8246be1], [0x914013ff, 0x910043ff]],
    ] as const) {
        const ops = words(sample("slots", 42, -1, 42, count).code);
        assert.deepEqual(ops.slice(0, reserve.length), reserve);
        const end = [...store, 0xb94003e0, ...restore, 0xd65f03c0];
        assert.deepEqual(ops.slice(-end.length), end);
    }
    const wide = words(sample("wide", 1, 2, 1, 4097).code);
    for (const reg of [0, 1, 2, 3]) assert.ok(wide.includes(0xb8646be0 + reg));
    assert.equal(sequence(sample, 2048).code.length, 32764);
});

test("AAPCS64 で参照実行器の結果と停止理由、SP と保存レジスタを照合する", t => {
    if (process.env.NEPL_AARCH64_EMULATE !== "1") {
        t.skip("Python に unicorn==2.1.4 を導入し、NEPL_AARCH64_EMULATE=1 を指定して再実行する");
        return;
    }
    const python = process.env.NEPL_PYTHON ?? "python";
    const probe = spawnSync(python, ["-X", "utf8", "-c", "from unicorn import UC_ARCH_ARM64, UC_MODE_ARM"],
                            { encoding: "utf8" });
    if ((probe.error && "code" in probe.error && probe.error.code === "ENOENT") || /(?:ImportError|ModuleNotFoundError)/.test(probe.stderr)) {
        t.skip("NEPL_PYTHON に Python のパスを指定し、unicorn==2.1.4 を導入する");
        return;
    }
    assert.equal(probe.status, 0, String(probe.error ?? probe.stderr));
    const file = path.resolve(__dirname, "../tests/compiler/aarch64_emulator.py");
    const cases = vectors(sample);
    for (const count of [1020, 1025, 4095, 4096, 4097]) {
        cases.push(sample("slots", 42, -1, 42, count));
        cases.push(sample("wide", -1, -2, -2, count), sample("wide", -1, 0, -1, count));
    }
    for (const n of [-65536, -43, 65534, 0x12340000, 0x7fffffff]) cases.push(sample("constant", n, 133, n));
    const result = spawnSync(python, ["-X", "utf8", file], {input: Buffer.concat(cases.map(pack)), encoding: "utf8"});
    assert.equal(result.status, 0, String(result.error ?? result.stderr));
    const runs = Number(result.stdout.trim());
    assert.equal(runs, cases.length * 2);
    const maxCode = Math.max(...cases.map(one => one.code.length));
    const maxStack = Math.max(...cases.map(one => one.frame));
    const zero = cases.filter(one => one.traps.some(([kind]) => kind === "zero")).length * 2;
    const overflow = cases.filter(one => one.traps.some(([kind]) => kind === "overflow")).length * 2;
    t.diagnostic(`${cases.length} 入力、2 配置、${runs} 回。正常復帰 ${runs - zero - overflow} 回、0 除算 ${zero} 回、商の範囲外 ${overflow} 回`);
    t.diagnostic(`検査した最大コード ${maxCode} バイト、最大スタック ${maxStack} バイト`);
});

// 出力の確保や更新が失敗した後も、同じ入力からもう一度生成できることを調べる。
const twice = imports + String.raw`
fn attempt %fn &IrFunction i32 \function:
    match arm::emit function:
        Result::Ok code:
            let size len &code
            free code
            size
        Result::Err error:
            match error:
                Aarch64Error::Buffer kind:
                    match kind:
                        StdErrorKind::OutOfMemory: -1
                        StdErrorKind::InvalidOperation: -2
                        _: -3
                Aarch64Error::LengthMismatch: -4
                _: -5

fn main %impure fn i32 i32 \literal:
    let at IrSpan 1 2 3
    let code %Vec IrInstruction unwrap_ok v::with_capacity 4
    let code unwrap_ok v::push code IrInstruction IrOp::Input 0 at
    let code unwrap_ok v::push code IrInstruction IrOp::Const literal at
    let pair IrBinary IrBinaryOp::Add IrValueId 0 IrValueId 1
    let code unwrap_ok v::push code IrInstruction IrOp::Binary pair at
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 2 at
    let function unwrap_ok ir::verify code
    let first attempt &function
    let second attempt &function
    ir::free function
    if eq second 48 first -6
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

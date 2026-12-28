#!/usr/bin/env node
// 同じ検証済み関数を Thumb 生成器と参照実行器へ渡す。エミュレータの起動は明示的に選ぶ。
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
const imports = commonImports + String.raw`#import "compiler/backend/arm/thumb" as thumb
#import "compiler/backend/arm/thumb" as { ThumbError }
`;

const harness = imports + String.raw`#extern "test" "limit" fn limit %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32

${support}
fn report %impure fn ThumbError i32 \error:
    match error:
        ThumbError::StackLimit info:
            limit info.required info.capacity info.span.file_id info.span.start info.span.end
        _:
            #intrinsic "unreachable"

fn inspect %impure fn &IrFunction impure fn i32 i32 \function\argument:
    match thumb::stack_size function:
        Result::Ok size: stack size
        Result::Err error:
            let _ report error
            unit
    match thumb::emit function:
        Result::Err error: report error
        Result::Ok code: reference function argument code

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
        identity: 0, constant: 0, add: 8, sub: 8, mul: 8, div: 8, rem: 8, eq: 16, min: 16,
        repeat: 8, eager: 16, transform: 8, chain: 8,
        guarded: 32, nested: 24, trapped: 8, longArm: 8,
        slots: Math.ceil(count / 2) * 8, wide: Math.ceil((count + 1) / 2) * 8,
    };
    const frame = frames[name];
    assert.deepEqual(run.limits, []);
    assert.deepEqual(run.stacks, [frame]);
    assert.deepEqual(run.traps, typeof expected === "number" ? [] : [[expected, trapIndex(name, expected)]]);
    if (typeof expected === "number") assert.equal(run.result, expected);
    assert.equal(run.code.length % 2, 0);
    assert.equal(run.code.readUInt16LE(run.code.length - 2), 0x4770);
    return { ...run, frame, argument };
}

function halves(code: Buffer) {
    return Array.from({ length: code.length / 2 }, (_, i) => code.readUInt16LE(i * 2));
}

test("条件分岐は選んだ側の値か実行時エラーを返す", () => {
    const cases = branchCases(sample);
    const code = halves(cases[0].code);
    assert.deepEqual(code.slice(12, 16), [0x2900, 0xd101, 0xf000, 0xb806]);
    assert.deepEqual(code.slice(20, 22), [0xf000, 0xb811]);
    assert.equal(code[16 + (code[15] & 0x7ff)], 0x2154);
    assert.equal(code[22 + (code[21] & 0x7ff)], 0x9800);
    assert.deepEqual(halves(cases[8].code).slice(14, 16), [0xf000, 0xbd18]);
});

test("AAPCS32 の入口と復帰、即値の各ビットを独立した命令符号で照合する", () => {
    assert.deepEqual(halves(sample("identity", 0, 42, 42).code), [0x4770]);
    for (const [value, words] of [
        [0, [0x2000]], [255, [0x20ff]], [256, [0xf240, 0x1000]],
        [0x1234, [0xf241, 0x2034]], [0xffff, [0xf64f, 0x70ff]],
        [0x10000, [0x2000, 0xf2c0, 0x0001]],
        [0x98761234 | 0, [0xf241, 0x2034, 0xf6c9, 0x0076]],
        [-1, [0xf64f, 0x70ff, 0xf6cf, 0x70ff]],
    ] as const) {
        const code = sample("constant", value, 123, value).code;
        assert.deepEqual(halves(code), [...words, 0x4770]);
    }
});

test("SP の調整、格納、読出しの即値の境界と、上限を超える参照を含む命令の範囲を検査する", () => {
    for (const [count, reserve, restore, last] of [
        [126, [0xb0fe], [0xb07e], [0x917d, 0x9800]],
        [127, [0xf2ad, 0x2d00], [0xf20d, 0x2d00], [0x917e, 0x9800]],
        [256, [0xf2ad, 0x4d00], [0xf20d, 0x4d00], [0x91ff, 0x9800]],
        [257, [0xf2ad, 0x4d08], [0xf20d, 0x4d08], [0xf8cd, 0x1400, 0x9800]],
        [1022, [0xf6ad, 0x7df8], [0xf60d, 0x7df8], [0xf8cd, 0x1ff4, 0x9800]],
        [1024, [0xf5ad, 0x5d80], [0xf50d, 0x5d80], [0xf8cd, 0x1ffc, 0x9800]],
    ] as const) {
        const words = halves(sample("slots", 42, -1, 42, count).code);
        assert.deepEqual(words.slice(0, reserve.length), reserve);
        assert.deepEqual(words.slice(-(last.length + restore.length + 1)), [...last, ...restore, 0x4770]);
    }
    const tooLarge = execute("slots", 0, 0, 1025);
    assert.deepEqual(tooLarge.limits, [[1025, 1024, 13, 1025, 1025], [1025, 1024, 13, 1025, 1025]]);
    assert.deepEqual(tooLarge.stacks, []);
    assert.equal(tooLarge.code.length, 0);
});

test("除数と商を検査してから SDIV を実行し、剰余には MLS を使う", () => {
    const start = [0xb082, 0x9000, 0x2102, 0x9101, 0x9900, 0x9a01, 0x2a00, 0xd100, 0xde01];
    const end = [0x9100, 0x9800, 0xb002, 0x4770];
    assert.deepEqual(halves(sample("div", 2, -7, -3).code),
        [...start, 0x1c53, 0xd102, 0x424b, 0xd700, 0xde02, 0xfb91, 0xf1f2, ...end]);
    assert.deepEqual(halves(sample("rem", 2, -7, -1).code),
        [...start, 0xfb91, 0xf3f2, 0xfb03, 0x1112, ...end]);
});

test("参照先の値を最後に読んだ後にだけ同じスロットを使い、長い式を 8 バイトに収める", () => {
    for (const n of [3, 4, 1025, 2048]) {
        const words = halves(sequence(sample, n).code);
        assert.equal(words[0], 0xb082);
        assert.equal(words.at(-2), 0xb002);
        assert.equal(words.at(-3), 0x9800 | ((n - 1) & 1));
    }
    const wide = halves(sample("wide", 1, 2, 1, 1023).code);
    assert.ok(wide.some((value, i) => value === 0xf8dd && wide[i + 1] === 0x1ffc));
    assert.ok(wide.some((value, i) => value === 0xf8dd && wide[i + 1] === 0x2ff8));
});

test("文書の例について機械語とスタックのバイト数を別々に確認する", () => {
    for (const [run, length, stack] of [
        [sample("identity", 0, 1, 1), 2, 0],
        [sample("constant", 42, 9, 42), 4, 0],
        [sample("add", 2, 9, 11), 22, 8],
        [sample("transform", 3, 7, 22), 34, 8],
        [sequence(sample, 1024), 8196, 8],
        [sequence(sample, 2048), 16388, 8],
        [sample("slots", 42, 3, 42, 1024), 5644, 4096],
    ] as const) {
        assert.equal(run.code.length, length);
        assert.equal(run.frame, stack);
    }
});

test("Cortex-M33 で参照値、停止理由、スタック使用量、レジスタの保存を照合する", t => {
    if (process.env.NEPL_THUMB_EMULATE !== "1") {
        t.skip("Python に unicorn==2.1.4 を導入し、NEPL_THUMB_EMULATE=1 を指定して再実行する");
        return;
    }
    const python = process.env.NEPL_PYTHON ?? "python";
    const probe = spawnSync(python, ["-X", "utf8", "-c", "from unicorn.arm_const import UC_CPU_ARM_CORTEX_M33"],
                            { encoding: "utf8" });
    if ((probe.error && "code" in probe.error && probe.error.code === "ENOENT") || /(?:ImportError|ModuleNotFoundError)/.test(probe.stderr)) {
        t.skip("NEPL_PYTHON に Python のパスを指定し、unicorn==2.1.4 を導入する");
        return;
    }
    assert.equal(probe.status, 0, String(probe.error ?? probe.stderr));
    const file = path.resolve(__dirname, "../tests/compiler/thumb_emulator.py");
    const cases = vectors(sample);
    const processResult = spawnSync(python, ["-X", "utf8", file], {input: Buffer.concat(cases.map(pack)), encoding: "utf8"});
    assert.equal(processResult.status, 0, String(processResult.error ?? processResult.stderr));
    const runs = Number(processResult.stdout.trim());
    assert.equal(runs, cases.length * 2);
    const maxCode = Math.max(...cases.map(one => one.code.length));
    const maxStack = Math.max(...cases.map(one => one.frame));
    const zero = cases.filter(one => one.traps.some(([kind]) => kind === "zero")).length * 2;
    const overflow = cases.filter(one => one.traps.some(([kind]) => kind === "overflow")).length * 2;
    t.diagnostic(`${cases.length} 入力、2 配置、${runs} 回。正常復帰 ${runs - zero - overflow} 回、0 除算 ${zero} 回、商の範囲外 ${overflow} 回`);
    t.diagnostic(`検査した最大コード ${maxCode} バイト、最大スタック ${maxStack} バイト`);
});

// 32 ビットの定数を加える関数は短い命令と長い命令の双方を含む。
// 出力の確保や更新が失敗した後も、同じ入力からもう一度生成できることを調べる。
const twice = imports + String.raw`
fn attempt %fn &IrFunction i32 \function:
    match thumb::emit function:
        Result::Ok code:
            let size len &code
            free code
            size
        Result::Err error:
            match error:
                ThumbError::Buffer kind:
                    match kind:
                        StdErrorKind::OutOfMemory: -1
                        StdErrorKind::InvalidOperation: -2
                        _: -3
                ThumbError::LengthMismatch: -4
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
    if eq second 28 first -6
`;

test("外部関数なしでも生成でき、確保に失敗した後は同じ関数を再利用できる", () => {
    const plain = compile(twice, sources);
    assert.deepEqual(WebAssembly.Module.imports(plain), []);
    const { main } = new WebAssembly.Instance(plain, {}).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(0x12345678), 28);
    const traced = compile(twice, { ...sources, ...allocatorFiles() });
    const ok = observe(traced, 0x12345678);
    assert.equal(ok.result, 28);
    assert.deepEqual(ok.requests.slice(-2), [28, 28]);
    assert.equal(ok.live.size, 0);
    const failed = observe(traced, 0x12345678, ok.requests.length - 1);
    assert.equal(failed.result, -1);
    assert.deepEqual(failed.requests, ok.requests);
    assert.equal(failed.live.size, 0);
});

test("全 28 バイトの各位置で追加失敗と長さの不一致を検出し、途中のバッファを解放する", () => {
    checkWriteFailures(twice, sources, 0x12345678, Array.from({ length: 28 }, (_, i) => i), {
        invalidOperation: -2, lengthMismatch: -4,
    });
});

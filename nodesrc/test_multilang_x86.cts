#!/usr/bin/env node
// 同じ検証済み関数を x86 生成器と参照実行器へ渡す。エミュレータの起動は明示的に選ぶ。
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
const { commonImports, support, makeRunner, sequence, vectors, pack }: import("./ir_fixture.cts").IrFixture = require("./ir_fixture.cts");
const imports = commonImports + String.raw`#import "compiler/backend/x86" as x
#import "compiler/backend/x86" as { X86Target, X86Error }
`;

const targets = ["I386SysV", "AMD64SysV", "WindowsX64"] as const;
type Target = typeof targets[number];

const harness = imports + String.raw`#extern "test" "limit" fn limit %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32

${support}
fn report %impure fn X86Error i32 \error:
    match error:
        X86Error::StackLimit info:
            limit info.required info.capacity info.span.file_id info.span.start info.span.end
        _:
            #intrinsic "unreachable" <> ()

fn inspect %impure fn &IrFunction impure fn i32 impure fn X86Target i32 \function\argument\target:
    match x::stack_size function target:
        Result::Ok size: stack size
        Result::Err error:
            let _ report error
            unit
    match x::emit function target:
        Result::Err error: report error
        Result::Ok code: reference function argument code

fn main %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32 \which\literal\argument\count\mode:
    let target match mode:
${targets.map((name, i) => `        ${i}: X86Target::${name}`).join("\n")}
        _:
            #intrinsic "unreachable" <> ()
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
            slots: Math.ceil(count / 4) * 16, wide: Math.ceil((count + 1) / 4) * 16,
        };
        const frame = target === "WindowsX64" ? 0 : frames[name];
        assert.deepEqual(run.limits, []);
        assert.deepEqual(run.stacks, [frame]);
        assert.deepEqual(run.traps, typeof expected === "number" ? [] : [[expected, 2]]);
        if (typeof expected === "number") assert.equal(run.result, expected);
        assert.equal(run.code.at(-1), 0xc3);
        return { ...run, frame, argument };
    };
}

function hex(s: string) {
    return Buffer.from(s.replaceAll(" ", ""), "hex");
}

// 32 ビットと 64 ビットの各命令符号は独立したアセンブル結果から得る。
test("引数の位置、32 ビットの即値、EAX への返却と RET を調べる", () => {
    for (const [target, identity] of [
        ["I386SysV", "8b 44 24 04 c3"],
        ["AMD64SysV", "89 f8 c3"],
        ["WindowsX64", "89 c8 c3"],
    ] as const) {
        const sample = forTarget(target);
        assert.deepEqual(sample("identity", 0, -1, -1).code, hex(identity));
        for (const n of [-2147483648, 0x98761234 | 0, -1, 0, 1, 127, 128, 255, 256, 65536, 2147483647]) {
            const code = sample("constant", n, 9, n).code;
            assert.equal(code.length, 6);
            assert.equal(code[0], 0xb8);
            assert.equal(code.readInt32LE(1), n);
        }
    }
});

test("IDIV の前に CDQ を置き、剰余は除数が −1 のときだけ IDIV を省く", () => {
    const sample = forTarget("AMD64SysV");
    const prefix = "48 83 ec 10 89 3c 24 b8 02 00 00 00 89 44 24 04 8b 04 24 8b 4c 24 04 ";
    const suffix = " 8b 44 24 08 48 83 c4 10 c3";
    for (const [name, expected, ops] of [
        ["add", -5, "01 c8 89 44 24 08"],
        ["sub", -9, "29 c8 89 44 24 08"],
        ["mul", -14, "0f af c1 89 44 24 08"],
        ["div", -3, "99 f7 f9 89 44 24 08"],
        ["rem", -1, "31 d2 83 f9 ff 74 03 99 f7 f9 89 54 24 08"],
    ] as const) assert.deepEqual(sample(name, 2, -7, expected).code, hex(prefix + ops + suffix));
    assert.ok(sample("eq", 2, 2, 1).code.includes(hex("39 c8 0f 94 c0 0f b6 c0")));
    const min = sample("min", 2, 1, 1).code;
    assert.ok(min.includes(hex("39 c8 0f 9c c0 0f b6 c0")));
    assert.ok(min.includes(hex("85 c0 75 02 89 d1")));
});

test("System V の即値、スロットの変位、4096 バイトごとの書き込みを照合する", () => {
    for (const target of ["I386SysV", "AMD64SysV"] as const) {
        const sample = forTarget(target);
        const p = target === "I386SysV" ? "" : "48 ";
        for (const [count, reserve, store, restore] of [
            [28, "83 ec 70", "89 44 24 6c", "83 c4 70"],
            [32, "81 ec 80 00 00 00", "89 44 24 7c", "81 c4 80 00 00 00"],
            [33, "81 ec 90 00 00 00", "89 84 24 80 00 00 00", "81 c4 90 00 00 00"],
            [1024, "81 ec 00 10 00 00", "89 84 24 fc 0f 00 00", "81 c4 00 10 00 00"],
            [1025, "81 ec 00 10 00 00 89 04 24 " + p + "83 ec 10", "89 84 24 00 10 00 00", "81 c4 10 10 00 00"],
        ] as const) {
            const { code } = sample("slots", 42, 9, 42, count);
            const start = hex(p + reserve);
            const end = hex(store + " 8b 04 24 " + p + restore + " c3");
            assert.deepEqual(code.subarray(0, start.length), start);
            assert.deepEqual(code.subarray(-end.length), end);
        }
    }
    const i386 = forTarget("I386SysV");
    assert.ok(i386("repeat", 8, -6, -42).code.includes(hex("8b 44 24 14")));
    assert.ok(i386("wide", 2, -1, -1, 31).code.includes(hex("8b 84 24 84 00 00 00")));
});

function checkLimit(count: number, name: "slots" | "wide" = "slots") {
    const run = execute(name, 42, 1, count, targets.indexOf("WindowsX64"));
    const fields = [name === "wide" ? count + 1 : count, 8, 13, count, count];
    assert.deepEqual(run.limits, [fields, fields]);
    assert.deepEqual(run.stacks, []);
    assert.equal(run.code.length, 0);
}

test("Windows x64 は 8 スロットまでホーム領域を使い、上限超過時は正確な位置を返す", () => {
    const sample = forTarget("WindowsX64");
    const code = sample("repeat", 8, -6, -42).code;
    assert.deepEqual(code.subarray(0, 8), hex("41 89 c8 44 89 44 24 08"));
    assert.ok(sample("slots", 42, 1, 42, 8).code.includes(hex("89 44 24 24 8b 44 24 08 c3")));
    checkLimit(9);
    checkLimit(1025);
    for (const target of targets) sequence(forTarget(target), 2048);
});

test("3 通りの ABI で戻り値、例外の原因、復帰先、スタックと保存レジスタを照合する", t => {
    if (process.env.NEPL_X86_EMULATE !== "1") {
        t.skip("Python に unicorn==2.1.4 を導入し、NEPL_X86_EMULATE=1 を指定して再実行する");
        return;
    }
    const python = process.env.NEPL_PYTHON ?? "python";
    const probe = spawnSync(python, ["-X", "utf8", "-c", "from unicorn import UC_ARCH_X86, UC_MODE_32, UC_MODE_64"],
                            { encoding: "utf8" });
    if ((probe.error && "code" in probe.error && probe.error.code === "ENOENT") || /(?:ImportError|ModuleNotFoundError)/.test(probe.stderr)) {
        t.skip("NEPL_PYTHON に Python のパスを指定し、unicorn==2.1.4 を導入する");
        return;
    }
    assert.equal(probe.status, 0, String(probe.error ?? probe.stderr));
    const file = path.resolve(__dirname, "../tests/compiler/x86_emulator.py");
    for (const target of targets) {
        const sample = forTarget(target);
        const cases = vectors((name, literal, argument, expected, count = 0) => {
            if (target === "WindowsX64" && (name === "slots" || name === "wide")) {
                checkLimit(count, name);
                return null;
            }
            return sample(name, literal, argument, expected, count);
        }).filter(one => one !== null);
        const counts = target === "WindowsX64" ? [4, 7] : [28, 31, 32, 33, 1024, 1025, 2048];
        for (const count of counts) {
            cases.push(sample("slots", 42, -1, 42, count));
            cases.push(sample("wide", -1, -2, -2, count), sample("wide", -1, 0, -1, count));
        }
        cases.push(sample("slots", 42, 3, 42, 8));
        const result = spawnSync(python, ["-X", "utf8", file, target],
                                 {input: Buffer.concat(cases.map(pack)), encoding: "utf8"});
        assert.equal(result.status, 0, String(result.error ?? result.stderr));
        const runs = Number(result.stdout.trim());
        assert.equal(runs, cases.length * 2);
        const maxCode = Math.max(...cases.map(one => one.code.length));
        const maxStack = Math.max(...cases.map(one => one.frame));
        const zero = cases.filter(one => one.traps.some(([kind]) => kind === "zero")).length * 2;
        const overflow = cases.filter(one => one.traps.some(([kind]) => kind === "overflow")).length * 2;
        t.diagnostic(`${target}、${cases.length} 入力、2 配置、${runs} 回。正常復帰 ${runs - zero - overflow} 回、0 除算 ${zero} 回、商の範囲外 ${overflow} 回`);
        t.diagnostic(`検査した最大コード ${maxCode} バイト、追加のスタックは最大 ${maxStack} バイト`);
    }
});

// 出力の確保や更新が失敗した後も、同じ入力からもう一度生成できることを調べる。
const twice = imports + String.raw`
fn attempt %fn &IrFunction i32 \function:
    match x::emit function X86Target::AMD64SysV:
        Result::Ok code:
            let size io_bytebuf_len &code
            io_bytebuf_free code
            size
        Result::Err error:
            match error:
                X86Error::Buffer kind:
                    match kind:
                        StdErrorKind::OutOfMemory: -1
                        StdErrorKind::InvalidOperation: -2
                        _: -3
                X86Error::LengthMismatch: -4
                _: -5

fn main %impure fn i32 i32 \literal:
    let at IrSpan 1 2 3
    let code %Vec IrInstruction unwrap_ok v::with_capacity 4
    let code unwrap_ok v::push code (IrInstruction (IrOp::Input 0) at)
    let code unwrap_ok v::push code (IrInstruction (IrOp::Const literal) at)
    let pair IrBinary IrBinaryOp::Add (IrValueId 0) (IrValueId 1)
    let code unwrap_ok v::push code (IrInstruction (IrOp::Binary pair) at)
    let code unwrap_ok v::push code (IrInstruction (IrOp::Return (IrValueId 2)) at)
    let function unwrap_ok ir::verify code
    let first attempt &function
    let second attempt &function
    ir::free function
    if eq second 38 first -6
`;

test("外部関数なしでも生成でき、確保に失敗した後は同じ関数を再利用できる", () => {
    const plain = compile(twice, sources);
    assert.deepEqual(WebAssembly.Module.imports(plain), []);
    const { main } = new WebAssembly.Instance(plain, {}).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(0x12345678), 38);
    const traced = compile(twice, { ...sources, ...allocatorFiles() });
    const ok = observe(traced, 0x12345678);
    assert.equal(ok.result, 38);
    assert.deepEqual(ok.requests.slice(-2), [38, 38]);
    assert.equal(ok.live.size, 0);
    const failed = observe(traced, 0x12345678, ok.requests.length - 1);
    assert.equal(failed.result, -1);
    assert.deepEqual(failed.requests, ok.requests);
    assert.equal(failed.live.size, 0);
});

test("全 38 バイトの各位置で追加失敗と長さの不一致を検出し、途中のバッファを解放する", () => {
    checkWriteFailures(twice, sources, 0x12345678, Array.from({ length: 38 }, (_, i) => i), {
        invalidOperation: -2, lengthMismatch: -4,
    });
});

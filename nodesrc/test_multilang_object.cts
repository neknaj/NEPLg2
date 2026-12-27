#!/usr/bin/env node
// NEPL が出力した機械語とオブジェクトの各欄を照合する。ホストでのリンクと実行は明示的に選択する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const os: typeof import("node:os") = require("node:os");
const { spawnSync }: typeof import("node:child_process") = require("node:child_process");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { allocatorFiles, observe }: import("./allocator_probe.cts").AllocatorProbe = require("./allocator_probe.cts");
const { checkWriteFailures }: import("./byte_builder_probe.cts").ByteBuilderProbe = require("./byte_builder_probe.cts");

const { compilerSources, rpnSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const sources = { ...compilerSources("alloc/io/endian/little", "std/env/cliarg", "std/env/cliarg/raw", "std/io/write"), ...rpnSources() };

const imports = String.raw`#entry main
#target core
#no_prelude
#import "../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/backend/x86" as x
#import "compiler/backend/x86" as { X86Error, X86Target }
#import "compiler/backend/object" as object
#import "compiler/backend/object" as { ObjectError, ObjectTarget }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
`;

const names = ["a", "_f12", "identity", "long_name", "nepl_transform", "fn_" + "x".repeat(260),
               "", "0x", "x.x", "x-y", "xあ", "空", "x y", "sum8", "sum9"];
const harness = imports + String.raw`#extern "test" "image" fn image %impure fn i32 unit
#extern "test" "machine" fn machine %impure fn i32 unit
#extern "test" "invalid" fn invalid %impure fn i32 i32
#extern "test" "limit" fn limit %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32

fn symbol %fn i32 Option str \index:
    match index:
${names.map((s, i) => `        ${i}: Option::Some "${s}"`).join("\n")}
        _: Option::None

fn report %impure fn ObjectError i32 \reason:
    match reason:
        ObjectError::EmptyName: 1
        ObjectError::InvalidName i: invalid i
        ObjectError::Code error:
            match error:
                X86Error::StackLimit info:
                    limit info.required info.capacity info.span.file_id info.span.start info.span.end
                _: -1
        ObjectError::TooLarge: -2
        ObjectError::Buffer _: -3
        ObjectError::LengthMismatch: -4
        _: -5

fn inspect %impure fn &IrFunction impure fn i32 impure fn str i32 \function\mode\name:
    let target if eq mode 0 ObjectTarget::AMD64Elf ObjectTarget::AMD64Coff
    match object::emit function target name:
        Result::Err reason: report reason
        Result::Ok bytes:
            let abi if eq mode 0 X86Target::AMD64SysV X86Target::WindowsX64
            let code unwrap_ok x::emit function abi
            let mut i 0
            while lt i io_bytebuf_len &bytes:
                do:
                    image unwrap io_bytebuf_byte_at &bytes i
                    set i add i 1
            set i 0
            while lt i io_bytebuf_len &code:
                do:
                    machine unwrap io_bytebuf_byte_at &code i
                    set i add i 1
            io_bytebuf_free code
            io_bytebuf_free bytes
            0

fn main %impure fn i32 impure fn i32 impure fn i32 i32 \mode\index\program:
    let source match program:
        0: "x"
        1: "x 3 * 1 +"
        2: "x 1 2 3 4 5 6 7 + + + + + + +"
        _: "x 1 2 3 4 5 6 7 8 + + + + + + + +"
    let function unwrap_ok rpn::compile 37 source
    let result inspect &function mode unwrap symbol index
    ir::free function
    result
`;

type Format = "elf" | "coff";
let backend: WebAssembly.Module | undefined;
function generate(format: Format, name: string, program = 0) {
    const image: number[] = [];
    const machine: number[] = [];
    const errors: number[][] = [];
    backend ??= compile(harness, sources);
    const { main } = new WebAssembly.Instance(backend, {
        test: {
            image(value: number) { image.push(value); },
            machine(value: number) { machine.push(value); },
            invalid(offset: number) { errors.push([offset]); return 2; },
            limit(...fields: number[]) { errors.push(fields); return 3; },
        },
    }).exports;
    assert.ok(typeof main === "function");
    const status: number = main(format === "elf" ? 0 : 1, names.indexOf(name), program);
    return { bytes: Buffer.from(image), code: Buffer.from(machine), status, errors };
}

function checkElf(bytes: Buffer, code: Buffer, name: string) {
    const u16 = (offset: number) => bytes.readUInt16LE(offset);
    const u32 = (offset: number) => bytes.readUInt32LE(offset);
    const u64 = (offset: number) => Number(bytes.readBigUInt64LE(offset));
    assert.deepEqual(bytes.subarray(0, 16), Buffer.from("7f454c46020101000000000000000000", "hex"));
    assert.deepEqual([u16(16), u16(18), u32(20), u64(24), u64(32), u64(40), u32(48)], [1, 62, 1, 0, 0, 64, 0]);
    assert.deepEqual([52, 54, 56, 58, 60, 62].map(u16), [64, 0, 0, 64, 6, 5]);
    const headers = Array.from({ length: u16(60) }, (_, i) => {
        const p = u64(40) + i * u16(58);
        const offset = u64(p + 24);
        const size = u64(p + 32);
        const alignment = u64(p + 48);
        const fields = [u32(p + 4), u64(p + 8), u64(p + 16), u32(p + 40), u32(p + 44), alignment, u64(p + 56)];
        assert.ok(offset + size <= bytes.length);
        if (alignment) assert.equal(offset % alignment, 0);
        return { name: u32(p), fields, body: bytes.subarray(offset, offset + size), offset };
    });
    const table = headers[u16(62)].body;
    const readName = (offset: number) => table.toString("ascii", offset, table.indexOf(0, offset));
    assert.deepEqual(headers.map(h => readName(h.name)), ["", ".text", ".note.GNU-stack", ".symtab", ".strtab", ".shstrtab"]);
    assert.deepEqual(headers.map(h => h.fields), [
        [0, 0, 0, 0, 0, 0, 0], [1, 6, 0, 0, 0, 16, 0], [1, 0, 0, 0, 0, 1, 0],
        [2, 0, 0, 4, 1, 8, 24], [3, 0, 0, 0, 0, 1, 0], [3, 0, 0, 0, 0, 1, 0],
    ]);
    assert.deepEqual(headers[1].body, code);
    assert.equal(headers[2].body.length, 0);
    const symbols = headers[3].body;
    assert.equal(symbols.length, 48);
    assert.deepEqual(symbols.subarray(0, 24), Buffer.alloc(24));
    assert.equal(symbols.readUInt32LE(24), 1);
    assert.deepEqual([...symbols.subarray(28, 32)], [0x12, 0, 1, 0]);
    assert.equal(symbols.readBigUInt64LE(32), 0n);
    assert.equal(symbols.readBigUInt64LE(40), BigInt(code.length));
    assert.deepEqual(headers[4].body, Buffer.from("\0" + name + "\0"));
    assert.equal(headers[5].offset + table.length, bytes.length);
}


function checkCoff(bytes: Buffer, code: Buffer, name: string) {
    const u16 = (offset: number) => bytes.readUInt16LE(offset);
    const u32 = (offset: number) => bytes.readUInt32LE(offset);
    assert.deepEqual([u16(0), u16(2), u32(4), u32(12), u16(16), u16(18)], [0x8664, 1, 0, 1, 0, 0]);
    assert.equal(bytes.toString("ascii", 20, 28), ".text\0\0\0");
    assert.deepEqual([28, 32, 36, 40, 44, 48, 52, 56].map(u32), [0, 0, code.length, 64, 0, 0, 0, 0x60500020]);
    const symbols = u32(8);
    assert.equal(symbols, u32(40) + u32(36));
    assert.deepEqual(bytes.subarray(u32(40), symbols), code);
    assert.deepEqual([u32(symbols + 8), u16(symbols + 12), u16(symbols + 14), bytes[symbols + 16], bytes[symbols + 17]],
                     [0, 1, 0x20, 2, 0]);
    const strings = symbols + 18;
    assert.equal(strings + u32(strings), bytes.length);
    if (name.length <= 8) {
        assert.equal(bytes.toString("ascii", symbols, symbols + 8), name.padEnd(8, "\0"));
        assert.equal(u32(strings), 4);
    } else {
        assert.deepEqual([u32(symbols), u32(symbols + 4)], [0, 4]);
        assert.equal(bytes.toString("ascii", strings + 4), name + "\0");
    }
}

for (const format of ["elf", "coff"] as const) {
    test(`${format} のヘッダ、節、シンボル名、機械語、出力の再現性を調べる`, () => {
        for (const name of names.slice(0, 6)) {
            for (const program of [0, 1]) {
                const run = generate(format, name, program);
                assert.equal(run.status, 0);
                assert.deepEqual(run.errors, []);
                if (program === 0) assert.deepEqual(run.code, Buffer.of(0x89, format === "elf" ? 0xf8 : 0xc8, 0xc3));
                (format === "elf" ? checkElf : checkCoff)(run.bytes, run.code, name);
                assert.deepEqual(generate(format, name, program).bytes, run.bytes);
            }
        }
    });

    test(`${format} のシンボル名が空のときと、使用できない文字があるときを区別する`, () => {
        const empty = generate(format, "");
        assert.equal(empty.status, 1);
        assert.equal(empty.bytes.length, 0);
        for (const [name, offset] of [["0x", 0], ["x.x", 1], ["x-y", 1], ["xあ", 1], ["空", 0], ["x y", 1]] as const) {
            const run = generate(format, name);
            assert.equal(run.status, 2);
            assert.deepEqual(run.errors, [[offset]]);
            assert.equal(run.bytes.length, 0);
        }
    });
}

test("COFF では 8 個の値を同時に保持でき、9 個目を要求した加算の位置を診断に保持する", () => {
    const accepted = generate("coff", "sum8", 2);
    assert.equal(accepted.status, 0);
    assert.deepEqual(accepted.errors, []);
    checkCoff(accepted.bytes, accepted.code, "sum8");
    const denied = generate("coff", "sum9", 3);
    assert.equal(denied.status, 3);
    assert.deepEqual(denied.errors, [[9, 8, 37, 18, 19]]);
    assert.equal(denied.bytes.length, 0);
    assert.equal(denied.code.length, 0);
    const elf = generate("elf", "sum9", 3);
    assert.equal(elf.status, 0);
    assert.deepEqual(elf.errors, []);
    checkElf(elf.bytes, elf.code, "sum9");
});

const twice = imports + String.raw`
fn attempt %fn &IrFunction fn ObjectTarget i32 \function\target:
    match object::emit function target "nepl_transform":
        Result::Ok bytes:
            let size io_bytebuf_len &bytes
            io_bytebuf_free bytes
            size
        Result::Err error:
            match error:
                ObjectError::Code reason:
                    match reason:
                        X86Error::Buffer _: -1
                        _: -2
                ObjectError::Buffer kind:
                    match kind:
                        StdErrorKind::OutOfMemory: -3
                        StdErrorKind::InvalidOperation: -4
                        _: -5
                ObjectError::LengthMismatch: -6
                _: -7

fn main %impure fn i32 i32 \mode:
    let function unwrap_ok rpn::compile 0 "x"
    let target if eq mode 0 ObjectTarget::AMD64Elf ObjectTarget::AMD64Coff
    let first attempt &function target
    let second attempt &function target
    ir::free function
    let expected if eq mode 0 564 104
    if eq second expected first -8
`;

test("機械語とオブジェクトの確保失敗を区別し、再試行後に両方の領域を解放する", () => {
    const plain = compile(twice, sources);
    assert.deepEqual(WebAssembly.Module.imports(plain), []);
    const traced = compile(twice, { ...sources, ...allocatorFiles() });
    for (const [target, size] of [[0, 564], [1, 104]]) {
        const ok = observe(traced, target);
        assert.equal(ok.result, size);
        assert.deepEqual(ok.requests.slice(-4), [3, size, 3, size]);
        assert.equal(ok.live.size, 0);
        for (const [before, status] of [[3, -1], [2, -3]]) {
            const run = observe(traced, target, ok.requests.length - before);
            assert.equal(run.result, status);
            assert.equal(run.live.size, 0);
        }
    }
});

test("ヘッダ、シンボル表、文字列表の書き込み失敗と長さの不一致を検出する", () => {
    for (const [target, offsets] of [[0, [3, 15, 63, 64, 447, 495, 499, 514, 563]],
                                     [1, [3, 19, 28, 59, 63, 67, 84, 88, 103]]] as const) {
        checkWriteFailures(twice, sources, target, offsets, { invalidOperation: -4, lengthMismatch: -6 });
    }
});


// バッファを二つ所有する一括追加の入口だけを、検査用の仮想ファイルで置き換える。
test("機械語をまとめて追加する時点で失敗した場合も、両方の領域を解放する", () => {
    const file = "stdlib/alloc/io/bytebuilder/append.nepl";
    const original = fs.readFileSync(path.resolve(__dirname, "..", file), "utf8");
    const signature = String.raw`pub fn byte_builder_push_bytebuf %fn ByteBuilder fn ByteBuf Result ByteBuilder ByteBuilderByteBufError \builder\bytes:`;
    assert.equal(original.split(signature).length, 2);
    const injected = original.replace(signature, `#extern "test" "inject" fn inject %fn i32 i32
${signature}
    match inject len &builder:
        1: Result::Err ByteBuilderByteBufError builder bytes StdErrorKind::InvalidOperation
        2:
            io_bytebuf_free bytes
            Result::Ok builder
        _: push_checked builder bytes

${signature.replace("pub fn byte_builder_push_bytebuf", "fn push_checked")}`);
    const module = compile(twice, { ...sources, ...allocatorFiles(), ["/" + file]: injected });
    for (const [target, offset] of [[0, 496], [1, 64]]) {
        for (const [fault, status] of [[1, -4], [2, -6]]) {
            const offsets: number[] = [];
            const run = observe(module, target, 0, {
                test: { inject(n: number) { offsets.push(n); return offsets.length === 1 ? fault : 0; } },
            });
            assert.deepEqual(offsets, [offset, offset]);
            assert.equal(run.result, status);
            assert.equal(run.live.size, 0);
        }
    }
});


const example = path.resolve(__dirname, "../examples/compiler/aot");
let command: WebAssembly.Module | undefined;
function emitExample(dir: string, args: string[]) {
    const { WASI }: typeof import("node:wasi") = require("node:wasi");
    command ??= compile(fs.readFileSync(path.join(example, "emit.nepl"), "utf8"), sources, false, "/examples/compiler/aot/emit.nepl");
    const out = path.join(dir, "image.bin");
    const err = path.join(dir, "diagnostics.txt");
    const stdout = fs.openSync(out, "w");
    const stderr = fs.openSync(err, "w");
    let status: number;
    try {
        const wasi = new WASI({version: "preview1", args: ["emit", ...args], stdout, stderr, returnOnExit: true});
        const instance = new WebAssembly.Instance(command, wasi.getImportObject() as WebAssembly.Imports);
        status = wasi.start(instance);
    } finally {
        fs.closeSync(stdout);
        fs.closeSync(stderr);
    }
    return { status, bytes: fs.readFileSync(out), message: fs.readFileSync(err, "utf8") };
}

function temporary(t: import("node:test").TestContext) {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "nepl-aot-"));
    t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
    return dir;
}

test("WASI の例から同じオブジェクトを取得し、引数の誤りは標準エラー出力だけに伝える", t => {
    const dir = temporary(t);
    for (const target of ["elf", "coff"] as const) {
        const run = emitExample(dir, [target]);
        assert.equal(run.status, 0);
        assert.equal(run.message, "");
        assert.deepEqual(run.bytes, generate(target, "nepl_transform", 1).bytes);
    }
    for (const [target, bits, machine] of [
        ["i386", 1, 3], ["thumb", 1, 40], ["aarch64", 2, 183],
        ["rv32i", 1, 243], ["rv32im", 1, 243], ["rv64i", 2, 243], ["rv64im", 2, 243],
    ] as const) {
        const run = emitExample(dir, [target]);
        assert.equal(run.status, 0, run.message);
        assert.equal(run.message, "");
        assert.equal(run.bytes[4], bits);
        assert.equal(run.bytes.readUInt16LE(18), machine);
    }
    for (const args of [[], ["unknown"], ["elf", "coff"]]) {
        const run = emitExample(dir, args);
        assert.equal(run.status, 1);
        assert.equal(run.bytes.length, 0);
        assert.match(run.message, /Usage: emit elf\|coff/);
    }
});

// 実行するのは同梱の C と、固定の式からここで生成したオブジェクトをリンクしたものに限る。
test("生成した機械語を C とリンクし、i32 の端点と 65536 個の連続値を検査する", t => {
    const mode = process.env.NEPL_OBJECT_LINK;
    if (!mode || mode === "0") {
        t.skip("Linux x86-64 または Windows x64 で NEPL_OBJECT_LINK=1 を指定する。Windows での ELF 検査は wsl を指定する");
        return;
    }
    const windows = process.platform === "win32";
    if (process.arch !== "x64" || (!windows && process.platform !== "linux")) {
        t.skip("ネイティブの検査には AMD64 の Linux または Windows が必要である");
        return;
    }
    assert.ok(["1", "wsl", "msvc", "all"].includes(mode), "NEPL_OBJECT_LINK は 1、wsl、msvc、all のいずれかである");
    assert.ok(windows || mode === "1", "Linux では NEPL_OBJECT_LINK=1 を指定する");
    const dir = temporary(t);
    fs.copyFileSync(path.join(example, "call.c"), path.join(dir, "call.c"));
    function run(file: string, args: string[]) {
        const result = spawnSync(file, args, { cwd: dir, encoding: "utf8", windowsHide: true });
        assert.equal(result.status, 0, String(result.error ?? result.stderr));
        return result.stdout.replaceAll("\r\n", "\n");
    }
    const options = ["-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "call.c"];
    const expected = "nepl_transform(7) = 22\n";
    if (!windows || mode === "wsl" || mode === "all") {
        const linux = (file: string, args: string[]) => windows ? run("wsl.exe", ["--exec", file, ...args]) : run(file, args);
        const elf = emitExample(dir, ["elf"]);
        assert.equal(elf.status, 0, elf.message);
        fs.writeFileSync(path.join(dir, "transform.o"), elf.bytes);
        linux("cc", [...options, "transform.o", "-Wl,--fatal-warnings", "-o", "linked"]);
        assert.equal(linux("./linked", []), expected);
        const stack = linux("readelf", ["-lW", "linked"]).split("\n").find(line => line.includes("GNU_STACK"));
        assert.match(stack ?? "", /\sRW\s/);
        t.diagnostic(`ELF ${elf.bytes.length} バイトを cc でリンクし、実行権限のないスタックを確認した`);
    }
    if (windows && mode !== "wsl") {
        const coff = emitExample(dir, ["coff"]);
        assert.equal(coff.status, 0, coff.message);
        fs.writeFileSync(path.join(dir, "transform.obj"), coff.bytes);
        const linkers = mode === "all" ? ["lld", "link"] : [mode === "msvc" ? "link" : "lld"];
        for (const linker of linkers) {
            const file = `linked-${linker}.exe`;
            run("clang", [...options, "transform.obj", "-fuse-ld=" + linker, "-o", file]);
            assert.equal(run(path.join(dir, file), []), expected);
            t.diagnostic(`COFF ${coff.bytes.length} バイトを clang と ${linker} でリンクし、実行結果を確認した`);
        }
    }
});

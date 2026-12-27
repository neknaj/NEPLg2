#!/usr/bin/env node
// 二つのコンパイラに標準入力を渡し、検査用ホストが受け取ったバイナリを新しい Wasm インスタンスで実行する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { beforeEach, test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { rpnSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

const root = path.resolve(__dirname, "..");
const sample = (name: string) => fs.readFileSync(path.join(root, "examples/compiler", name + ".nepl"), "utf8");
let nepl: WebAssembly.Module;
let rpn: WebAssembly.Module;
beforeEach(() => {
    if (nepl && rpn) return;
    const files = loadStdlibVfsFromFs(path.join(root, "stdlib"));
    nepl = compile(sample("neplc"), files);
    rpn = compile(sample("rpn/main"), { ...files, ...rpnSources() }, false, "/examples/compiler/rpn/main.nepl");
});

type Channel = "input" | "output" | "diagnostic" | "none";

// 書き込みのたびに部分転送を行う。memory.grow 後のビューを再取得し、UTF-8 のバイト途中の分割も検査する。
function run(compiler: WebAssembly.Module, source: string | Buffer, failed: Channel = "none") {
    const input = typeof source === "string" ? Buffer.from(source) : source;
    const stdout: Buffer[] = [];
    const stderr: Buffer[] = [];
    let offset = 0;
    const { exports } = new WebAssembly.Instance(compiler, {
        wasi_snapshot_preview1: {
            fd_read(fd: number, base: number, count: number, read: number) {
                assert.equal(fd, 0);
                assert.ok(count > 0);
                if (failed === "input") return 5;
                const data = Buffer.from((exports.memory as WebAssembly.Memory).buffer);
                const size = Math.min(7, data.readUInt32LE(base+4), input.length-offset);
                input.copy(data, data.readUInt32LE(base), offset, offset+size);
                data.writeUInt32LE(size, read);
                offset += size;
                return 0;
            },
            fd_write(fd: number, base: number, count: number, written: number) {
                assert.ok(fd===1 || fd===2);
                assert.ok(count > 0);
                if ((failed==="output" && fd===1) || (failed==="diagnostic" && fd===2)) return 5;
                const data = Buffer.from((exports.memory as WebAssembly.Memory).buffer);
                const ptr = data.readUInt32LE(base);
                const size = Math.min(5, data.readUInt32LE(base+4));
                (fd===1 ? stdout : stderr).push(Buffer.from(data.subarray(ptr,ptr+size)));
                data.writeUInt32LE(size, written);
                return 0;
            },
            proc_exit(status: number) { throw Error(`main returned through proc_exit(${status})`); },
        },
    });
    const status = (exports.main as () => number)();
    return {status, bytes:Buffer.concat(stdout), diagnostic:Buffer.concat(stderr).toString("utf8")};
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
    assert.match(tooMany.diagnostic, /0 to 4 i32 arguments/);
    const unknown = run(rpn, "x1");
    assert.equal(unknown.status, 1);
    assert.equal(unknown.bytes.length, 0);
    assert.match(unknown.diagnostic, /x or x0/);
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

test("入力の位置と修正方法を標準エラーに出力し、失敗時に Wasm を生成しない", () => {
    for (const [src,code,token] of [
        ["//: 日本語\r\n"+program("bad x"), "resolve.identifier.undefined", "bad"],
        [program("0xZ"), "type.literal.int_invalid", "Z"],
        [program("1_000"), "resolve.identifier.undefined", "_000"],
        [program("x;"), "wasm.body", ";"],
    ] as const) {
        const {status,bytes,diagnostic} = run(nepl,src);
        const start = Buffer.from(src).lastIndexOf(token);
        assert.equal(status,1,src);
        assert.equal(bytes.length,0);
        assert.ok(diagnostic.startsWith(`error[${code}]`),diagnostic);
        assert.ok(diagnostic.includes(`<stdin>:${src.trimEnd().split("\n").length} (bytes ${start}..${start+Buffer.byteLength(token)})`),diagnostic);
        assert.match(diagnostic,/help: \S/);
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

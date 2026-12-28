import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, realpathSync, writeFileSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../../", import.meta.url));
const out = resolve(process.argv[2] || join(root, "tmp", "benchmarks", "stdio"));
const rounds = Number(process.env.NEPL_BENCH_ROUNDS ?? 8);
assert.ok(Number.isSafeInteger(rounds) && rounds > 0);
const exe = process.platform === "win32" ? ".exe" : "";
const nepl = process.env.NEPL_CLI || join(root, "target/release/nepl-cli" + exe);
const clang = process.env.CLANG || "clang";
const rustc = process.env.RUSTC || "rustc";
const python = process.env.PYTHON || "python";
const node = process.execPath;
const wasmtime = process.env.WASMTIME || "wasmtime";
const sysroot = process.env.WASI_SYSROOT;
assert.ok(sysroot, "set WASI_SYSROOT to the wasi-sdk sysroot");
const lib = join(sysroot, "lib/wasm32-wasip1");
assert.ok(existsSync(join(lib, "libc.a")), "WASI libc not found");
function version(cmd: string, ...args: string[]) {
    return execFileSync(cmd, args, { encoding: "utf8", windowsHide: true }).trim();
}
const rustHost = version(rustc, "-vV").match(/^host: (.+)$/m)?.[1]?.trim();
assert.ok(rustHost);
const lld = join(version(rustc, "--print", "sysroot"), "lib/rustlib", rustHost, "bin/rust-lld" + exe);
const versions = {
    node: process.versions.node, v8: process.versions.v8, clang: version(clang, "--version").split("\n")[0].trim(),
    rustc: version(rustc, "-V"), python: version(python, "--version"), wasmtime: version(wasmtime, "--version"),
};
const cache = join(root, "benchmarks/stdio/cache.cjs");
const expected = new Map([
    ["hello", "Hello World!\nこんにちは世界!\n"], ["fib", "9227465\n"],
    ["f7", "29200\n"], ["f10", "9369126\n"], ["f12", "507910465\n"],
]);
const cases = process.argv.slice(3);
if (cases.length === 0) cases.push("hello", "fib", "f7");
assert.equal(new Set(cases).size, cases.length);
const source = (name: string) => readFileSync(join(root, name), "utf8").replaceAll("\r\n", "\n");
function sources(suite: string) {
    assert.ok(expected.has(suite), "unknown input " + suite);
    const path = join(out, suite);
    mkdirSync(path, { recursive: true });
    const file = (name: string) => join(path, name);
    const hello = suite === "hello", fib = suite === "fib";
    const dir = "benchmarks/" + (hello ? "stdio/hello" : fib ? "recursive-fibonacci" : "fannkuch-redux");
    assert.notEqual(realpathSync(path), realpathSync(join(root, dir)), "choose a separate output directory");
    const n = Number(suite.slice(1));
    let neplText = source(hello ? "examples/helloworld.nepl" : dir + "/main.nepl");
    if (!hello) {
        neplText = neplText.replace("#target core", "#target std")
            .replace("#no_prelude", '#import "std/stdio" as *')
            .replace(/fn main %fn void i32 \\void:\n    (.+)\n?$/, "fn main %impure fn void unit \\void:\n    println $1;\n")
            .replace("fannkuch 7", "fannkuch " + n);
        assert.ok(neplText.includes("    println "));
    }
    writeFileSync(file("main.nepl"), neplText);
    for (const ext of ["c", "rs", "cjs", "py"]) {
        let text = source(dir + (fib && ext === "cjs" ? "/main.mjs" : "/main." + ext));
        if (fib && ext === "c") {
            text = "#include <stdio.h>\n" + text + '\nint main(void) {\n    printf("%d\\n", run());\n    return 0;\n}\n';
        }
        if (fib && ext === "rs") {
            text = text.slice(text.indexOf("fn fib"), text.indexOf("#[no_mangle]")) + 'fn main() {\n    println!("{}", fib(35));\n}\n';
        }
        if (fib && ext === "cjs") text = text.replace("export function run", "function run") + "\nconsole.log(run());\n";
        if (!hello && !fib) {
            text = text.replaceAll("fannkuch(7)", "fannkuch(" + n + ")")
                .replace("volatile int n = 7;", "volatile int n = " + n + ";")
                .replace("black_box(7)", "black_box(" + n + ")")
                .replaceAll('target_family = "wasm"', 'target_os = "unknown"')
                .replaceAll("defined(__wasm__)", "(defined(__wasm__) && !defined(__wasi__))");
        }
        writeFileSync(file("main." + ext), text);
    }
    return file;
}

type Command = [string, ...string[]];
interface Build { name: string; product: string; commands: Command[]; run: Command; }
function plans(file: (name: string) => string): Build[] {
    const cpp = file("main.c"), rs = file("main.rs"), js = file("main.cjs"), py = file("main.py");
    const wasm = (artifact: string): Command => [wasmtime, "run", artifact];
    const rustArgs = ["-C", "opt-level=3", "-C", "panic=abort", "-C", "strip=symbols"];
    const rustNative = file("rust-native" + exe), cNative = file("c-native" + exe);
    const pyc = file("main.pyc"), cached = file("code.cache");
    const targets: Build[] = [
        { name: "nepl", product: file("nepl.wasm"), commands: [
            [nepl, "-i", file("main.nepl"), "--target", "std", "--profile", "release", "--emit", "wasm", "-o", file("nepl")],
        ], run: wasm(file("nepl.wasm")) },
        { name: "c", product: file("c.wasm"), commands: [
            [clang, "--target=wasm32-wasip1", "--sysroot=" + sysroot, "-O3", "-c", cpp, "-o", file("c.o")],
            [lld, "-flavor", "wasm", "--strip-all", join(lib, "crt1-command.o"), file("c.o"), "-L", lib, "-lc", "-o", file("c.wasm")],
        ], run: wasm(file("c.wasm")) },
        { name: "rust", product: file("rust.wasm"), commands: [
            [rustc, "--target=wasm32-wasip1", ...rustArgs, rs, "-o", file("rust.wasm")],
        ], run: wasm(file("rust.wasm")) },
        { name: "c-native", product: cNative, commands: [
            [clang, "-O3", cpp, "-o", cNative],
        ], run: [cNative] },
        { name: "rust-native", product: rustNative, commands: [
            [rustc, ...rustArgs, rs, "-o", rustNative],
        ], run: [rustNative] },
        { name: "js", product: cached, commands: [
            [node, "--no-lazy", cache, js, cached],
        ], run: [node, js] },
        { name: "py", product: pyc, commands: [
            [python, "-X", "utf8", "-c", "import py_compile,sys; py_compile.compile(sys.argv[1],sys.argv[2],doraise=True)", py, pyc],
        ], run: [python, "-X", "utf8", py] },
    ];
    if (process.env.NEPL_BENCH_WINDOWS === "1") {
        assert.equal(process.platform, "win32");
        const product = file("nepl-native.exe");
        targets.push({ name: "nepl-native", product, commands: [
            [nepl, "-i", file("main.nepl"), "--target", "llvm-windows", "--profile", "release", "--emit", "llvm", "-o", file("nepl-native")],
            [clang, "--target=x86_64-pc-windows-msvc", "-O3", file("nepl-native.ll"), "kernel32.lib", "-o", product],
        ], run: [product] });
    }
    return targets;
}
const work = cases.map(suite => ({ suite, expected: expected.get(suite), plans: plans(sources(suite)) }));
if (process.env.NEPL_BENCH_PLAN) {
    writeFileSync(process.env.NEPL_BENCH_PLAN, JSON.stringify({ versions, work }, null, 2) + "\n");
    process.exit(0);
}
function invoke([command, ...args]: Command) {
    const start = performance.now();
    const stdout = execFileSync(command, args, { windowsHide: true, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
    return { ms: performance.now() - start, stdout: stdout.replaceAll("\r\n", "\n") };
}
interface RecordTime { suite: string; name: string; round: number; ms: number; stages?: number[]; bytes?: number }
const records: RecordTime[] = [];
function report(kind: string, start: Date) {
    writeFileSync(join(out, kind + ".json"), JSON.stringify({ start, end: new Date(), versions, rounds, records }, null, 2) + "\n");
    for (const suite of cases) {
        for (const name of new Set(records.map(r => r.name))) {
            const times = records.filter(r => r.suite === suite && r.name === name && r.round >= 0).map(r => r.ms).sort((a, b) => a - b);
            if (times.length === 0) continue;
            const median = (times[Math.floor((times.length - 1) / 2)] + times[Math.floor(times.length / 2)]) / 2;
            console.log(kind, suite, name, median.toFixed(2), times[0].toFixed(2), times.at(-1)!.toFixed(2));
        }
    }
}
const start = new Date();
const references = new Map<string, Buffer>();
for (let round = -1; round < rounds; ++round) {
    const rotation = Math.max(0, round);
    for (let j = 0; j < work.length; ++j) {
        const { suite, plans } = work[(j + rotation) % work.length];
        for (let k = 0; k < plans.length; ++k) {
            const { name, commands, product } = plans[(k + rotation) % plans.length];
            rmSync(product, { force: true });
            const stages = commands.map(cmd => invoke(cmd).ms);
            const data = readFileSync(product);
            assert.ok(data.length > 0);
            if (product.endsWith(".wasm")) {
                const key = suite + "/" + name;
                if (round < 0) references.set(key, data);
                else assert.ok(data.equals(references.get(key)!), "Wasm changed for " + key);
            }
            records.push({ suite, name, round, ms: stages.reduce((a, b) => a + b, 0), stages, bytes: data.length });
        }
    }
    console.log("build", round, new Date());
}
report("compile", start);
if (process.env.NEPL_BENCH_COMPILE_ONLY === "1") process.exit(0);
records.length = 0;
const execution = new Date();
for (let round = -1; round < rounds; ++round) {
    const rotation = Math.max(0, round);
    for (let j = 0; j < work.length; ++j) {
        const { suite, plans } = work[(j + rotation) % work.length];
        if (round >= 0 && !["hello", "fib", "f7"].includes(suite)) continue;
        for (let k = 0; k < plans.length; ++k) {
            const { name, run, product } = plans[(k + rotation) % plans.length];
            const { ms, stdout } = invoke(run);
            assert.equal(stdout, expected.get(suite), suite + "/" + name);
            if (round === -1 && (name === "js" || name === "py")) {
                const use: Command = name === "js" ? [node, "--no-lazy", cache, run[1], product, "run"] : [python, "-X", "utf8", product];
                assert.equal(invoke(use).stdout, stdout, "stored " + name);
            }
            records.push({ suite, name, round, ms });
        }
    }
    console.log("run", round, new Date());
}
report("run", execution);

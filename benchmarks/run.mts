import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const fixtures = new Map([
    ["recursive-fibonacci", new Map([[35, 9227465]])],
    ["fannkuch-redux", new Map([[7, 228 * 128 + 16], [10, 73196 * 128 + 38], [12, 3968050 * 128 + 65]])],
    // 深さ d の節点数は 2^(d+1) - 1。直前の値を 31 倍して各深さの合計を加え、下位 32 ビットを符号付きで読む。
    ["binary-trees", new Map([[4, 9566448], [9, -1915547106], [10, 1524746800]])],
]);
const repeat = process.argv[2] === "--repeat-builds";
const cases = repeat ? [
    { id: "fib", suite: "recursive-fibonacci", n: 35 },
    ...[7, 10, 12].map(n => ({ id: "f" + n, suite: "fannkuch-redux", n })),
] : [{ id: process.argv[2] + "-" + process.argv[3], suite: process.argv[2], n: Number(process.argv[3]) }];
assert.ok(process.argv.length <= (repeat ? 4 : 5) && cases.every(c => fixtures.get(c.suite)?.has(c.n)),
    "use --repeat-builds [dir] or recursive-fibonacci 35, fannkuch-redux 7|10|12, binary-trees 4|9|10 [dir]");
const dir = resolve(process.argv[repeat ? 3 : 4] || join(root, "tmp", "benchmarks", repeat ? "compile" : cases[0].id));
const exe = process.platform === "win32" ? ".exe" : "";
const cli = resolve(process.env.NEPL_CLI || join(root, "target/release/nepl-cli" + exe));
assert.ok(existsSync(cli), "build nepl-cli in release mode or set NEPL_CLI");
const rustc = process.env.RUSTC || "rustc";
const clang = process.env.CLANG || "clang";
function version(file: string, ...args: string[]) {
    return execFileSync(file, args, { encoding: "utf8", windowsHide: true }).trim();
}
const rustHost = version(rustc, "-vV").match(/^host: (.+)$/m)?.[1]?.trim();
assert.ok(rustHost, "rustc host");
const lld = join(version(rustc, "--print", "sysroot"), "lib/rustlib", rustHost, "bin/rust-lld" + exe);
const versions = { cli, clang: version(clang, "--version"), rustc: version(rustc, "-vV") };
const routes = ["nepl", "nepl-opt", "c", "rust"];
const sourceDirs = new Set([...fixtures.keys(), "stdio/hello"].map(name => realpathSync(join(root, "benchmarks", name))));
const work = cases.map(({ id, suite, n }) => {
    const input = join(root, "benchmarks", suite);
    const out = repeat ? join(dir, id) : dir;
    mkdirSync(out, { recursive: true });
    assert.ok(!sourceDirs.has(realpathSync(out)), "choose a separate output directory");
    const file = (name: string) => join(out, name);
    const cFlags = ["--target=wasm32-unknown-unknown"];
    const libraries: string[] = [];
    if (suite === "binary-trees") {
        // C の malloc と free は wasi-libc から静的にリンクする。起動コードと標準入出力は使わない。
        const sysroot = process.env.WASI_SYSROOT;
        assert.ok(sysroot, "set WASI_SYSROOT to the wasi-sdk sysroot for binary-trees");
        const libc = resolve(sysroot, "lib/wasm32-wasip1/libc.a");
        assert.ok(existsSync(libc), "WASI libc not found at " + libc);
        cFlags[0] = "--target=wasm32-wasip1";
        cFlags.push("--sysroot=" + resolve(sysroot), "-DNEPL_BENCH_EXPORT");
        libraries.push(libc);
    }
    for (const lang of ["nepl", "c", "rs"]) {
        const name = "main." + lang;
        let source = readFileSync(join(input, name), "utf8");
        if (suite === "fannkuch-redux") {
            const marker = lang === "nepl" ? "fannkuch 7" : "fannkuch(7)";
            assert.equal(source.split(marker).length, 2);
            source = source.replace(marker, marker.replace("7", String(n)))
                .replace("volatile int n = 7;", "volatile int n = " + n + ";")
                .replace("black_box(7)", "black_box(" + n + ")");
        } else if (suite === "binary-trees") {
            const marker = lang === "nepl" ? "let n 10" : "benchmark(10)";
            assert.equal(source.split(marker).length, 2);
            source = source.replace(marker, marker.replace("10", String(n)));
        }
        writeFileSync(file(name), source);
    }
    return { id, suite, n, input, file, cFlags, libraries };
});

type Step = { tool: string, args: string[], ms: number };
function compile({ file, cFlags, libraries }: typeof work[number], name: string, steps: Step[]) {
    const stage: Record<string, number> = {};
    function build(label: string, output: string, tool: string, ...args: string[]) {
        // 前の回に生成した中間ファイルを誤って再利用しないようにする。
        rmSync(output, { force: true });
        const start = performance.now();
        execFileSync(tool, args, { cwd: root, stdio: "inherit", windowsHide: true });
        const ms = performance.now() - start;
        assert.ok(existsSync(output), "missing build product " + output);
        steps.push({ tool: basename(tool), args, ms });
        stage[label] = ms;
    }
    const wasm = file(name + ".wasm");
    const common = ["-i", file("main.nepl"), "--profile", "release", "-o", file("nepl")];
    if (name === "nepl") {
        build("nepl", wasm, cli, ...common, "--target", "core", "--emit", "wasm");
    } else if (name === "rust") {
        build("rustc", wasm, rustc, "--target=wasm32-unknown-unknown", "--crate-type", "cdylib", "-C", "opt-level=3",
            "-C", "panic=abort", "-C", "strip=symbols", file("main.rs"), "-o", wasm);
    } else {
        const llvm = name === "nepl-opt";
        const source = file(llvm ? "nepl.ll" : "main.c");
        if (llvm) build("nepl", source, cli, ...common, "--target", "llvm", "--emit", "llvm", "--test-mode", "--llvm-test-entry");
        const flags = llvm ? ["--target=wasm32-unknown-unknown"] : cFlags;
        const obj = file(name + ".o");
        build("clang", obj, clang, ...flags, "-O3", "-c", source, "-o", obj);
        build("link", wasm, lld, "-flavor", "wasm", "--no-entry", "--export=" + (llvm ? "nepl_test_main" : "run"),
            "--strip-all", obj, ...(llvm ? [] : libraries), "-o", wasm);
    }
    return { data: readFileSync(wasm), stage, total: Object.values(stage).reduce((a, b) => a + b, 0) };
}

if (repeat) {
    const rounds = 8;
    const references = new Map<string, Buffer>();
    const raw = [];
    const start = new Date();
    for (let round = -1; round < rounds; ++round) {
        const rotation = Math.max(round, 0);
        for (let j = 0; j < work.length; ++j) {
            const task = work[(j + rotation) % work.length];
            for (let k = 0; k < routes.length; ++k) {
                const name = routes[(k + rotation) % routes.length];
                const { data, stage, total } = compile(task, name, []);
                const key = task.id + "/" + name;
                if (round < 0) {
                    assert.ok(WebAssembly.validate(data), "invalid Wasm for " + key);
                    references.set(key, data);
                } else {
                    assert.ok(data.equals(references.get(key)!), "Wasm changed for " + key + " in round " + round);
                }
                raw.push({ suite: task.id, name, round, stage, total, bytes: data.length });
            }
        }
        writeFileSync(join(dir, "compile.json"), JSON.stringify({
            start, end: new Date(), versions, cases, rounds, raw,
        }, null, 2) + "\n");
        console.log("build", round, new Date());
    }
    process.exit(0);
}

const { suite, n, input, file } = work[0];
const expected = fixtures.get(suite)!.get(n)!;
const steps: Step[] = [];
for (const name of routes) compile(work[0], name, steps);
writeFileSync(file("build.json"), JSON.stringify({
    suite, n, date: new Date(), ...versions, steps,
}, null, 2) + "\n");
if (process.env.NEPL_BENCH_BUILD_ONLY === "1") process.exit(0);
const files = routes.map(name => file(name + ".wasm"));
if (suite === "recursive-fibonacci") files.push(join(input, "main.mjs"));
execFileSync(process.execPath, [
    join(root, "benchmarks/measure.mts"), file("measure.json"), String(expected),
    String(n === 12 ? 4 : files.length * 2), ...(suite === "binary-trees" ? ["--fresh-instance"] : []), ...files,
], {
    stdio: "inherit", windowsHide: true,
    env: { ...process.env, NEPL_BENCH_WARMUP: n === 12 ? "0" : "2" },
});

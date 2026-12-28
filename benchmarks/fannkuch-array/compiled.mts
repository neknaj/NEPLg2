// 同じ入力を Windows x64 と Chrome に渡す。各経路の成果物と記録は別々のディレクトリに置く。
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { copyFileSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(import.meta.url);
const here = fileURLToPath(new URL("./", import.meta.url));
const variants = ["nepl-llvm", "nepl-direct", "c", "rust"] as const;
type Variant = typeof variants[number];
const cases = [
    { name: "f7", kernel: 0, n: 7, count: 1, expected: 228 * 128 + 16 },
    { name: "f10", kernel: 0, n: 10, count: 1, expected: 73_196 * 128 + 38 },
];
const host = "x86_64-pc-windows-msvc";
const wasm = "wasm32-unknown-unknown";
const mode = process.argv[2];
const usage = "compiled.mts build|verify|measure <output> [nepl-llvm|nepl-direct|c|rust] [f7|f10] [--checks]";
assert.equal(process.platform, "win32", "Windows x64 is required for the native timer");
assert.equal(process.arch, "x64");
assert.ok(["build", "verify", "measure"].includes(mode) && process.argv[3], usage);

// browser-runner は 1 組の native.exe と chrome.wasm を担当する。
// 経路ごとに同じ実行器を起動し、選択した入力だけを引数として渡す。
function dispatch() {
    const args = process.argv.slice(4);
    const checking = args.includes("--checks");
    assert.equal(new Set(args).size, args.length, usage);
    const selected = variants.filter(name => args.includes(name));
    const names = cases.map(c => c.name).filter(name => args.includes(name));
    assert.equal(args.length, selected.length + names.length + Number(checking), usage);
    assert.ok(!checking || mode !== "measure", "counter checks are separate from measurements");
    assert.ok(mode !== "build" || !names.length, "build uses runtime arguments for both inputs");
    const routes = selected.length ? selected : variants;
    const directory = resolve(process.argv[3], checking ? "checks" : ".");
    if (checking && mode === "build") {
        execFileSync(process.execPath, [join(here, "compiled-checks.mts"), join(directory, "sources")],
            { stdio: "inherit", windowsHide: true });
    }
    for (const route of routes) {
        const reuse = route === "nepl-direct" && routes.some(v => v === "nepl-llvm");
        execFileSync(process.execPath, [script, mode, join(directory, route), ...names], {
            stdio: "inherit", windowsHide: true,
            env: { ...process.env, NEPL_ARRAY_ROUTE: route, NEPL_ARRAY_CHECKS: checking ? "1" : "0",
                NEPL_ARRAY_REUSE_NATIVE: reuse ? "1" : "0" },
        });
    }
}

function version(command: string, ...args: string[]) {
    return execFileSync(command, args, { encoding: "utf8", windowsHide: true }).trim();
}

// 直接生成する Wasm では、C の run と同じ引数検査と 1 回の呼び出しを NEPL で記述する。
function directProgram(source: string) {
    const marker = /^#entry fannkuch[ \t]*\r?$/gm;
    assert.equal(source.match(marker)?.length, 1);
    return source.replace(marker, "#entry run") + [
        "", "pub fn run %impure fn i32 impure fn i32 impure fn i32 i32 \\kernel\\n\\count:",
        "    if and eq kernel 0 eq count 1 fannkuch n -1", "",
    ].join("\n");
}

async function run(route: Variant) {
    // 親プロセスでは browser-runner に経路名や --checks を渡さない。
    const { benchmark, dir, hash, nativeName, product, root } = await import("../browser-runner.mts");
    const checking = process.env.NEPL_ARRAY_CHECKS === "1";
    assert.ok(!checking || mode !== "measure");
    const driver = join(here, "driver.c");
    const name = route === "c" ? "main.c" : route === "rust" ? "main.rs" : "main.nepl";
    const source = join(checking ? resolve(dir, "../sources") : here, name);
    const digest = (path: string) => hash(readFileSync(path));
    const inputs: Record<string, string> = {
        route, variant: checking ? "counter-checks" : "timed", program: digest(source),
        kernel: digest(join(here, name)), driver: digest(driver), script: digest(script),
        runner: digest(join(here, "../browser-runner.mts")),
    };
    if (checking) {
        inputs.reference = digest(join(here, "variants.mts"));
        inputs.instrumentation = digest(join(here, "compiled-checks.mts"));
        inputs.counts = digest(resolve(dir, "../sources/expected.json"));
    }

    function build() {
        assert.notEqual(realpathSync(dir), realpathSync(here));
        const cli = resolve(process.env.NEPL_CLI || join(root, "target/release/nepl-cli.exe"));
        const clang = process.env.CLANG || "clang";
        const rustc = process.env.RUSTC || "rustc";
        const rustVersion = route === "nepl-direct" ? undefined : version(rustc, "-vV");
        const rustHost = rustVersion?.match(/^host: (\S+)/m)?.[1];
        const lld = rustHost && join(version(rustc, "--print", "sysroot"), "lib/rustlib", rustHost, "bin/rust-lld.exe");
        const commands: string[][] = [];
        const detail: Record<string, string> = {};
        function produce(tool: string, ...args: string[]) {
            commands.push([tool, ...args]);
            const result = spawnSync(tool, args, { cwd: dir, encoding: "utf8", windowsHide: true });
            assert.ifError(result.error);
            assert.equal(result.status, 0, [tool, ...args].join(" ") + "\n" + result.stdout + result.stderr);
            return result.stdout + "\n" + result.stderr;
        }
        function windows(kernel: string, ...libraries: string[]) {
            produce(clang, "--target=" + host, "-O3", driver, kernel, ...libraries.flatMap(name => ["-Xlinker", name]), "-o", nativeName);
        }
        function browser(kernel: string, ...libraries: string[]) {
            assert.ok(lld, "rustc -vV did not report its host triple");
            produce(clang, "--target=" + wasm, "-ffreestanding", "-O3", "-c", driver, "-o", "driver.o");
            produce(lld, "-flavor", "wasm", "--no-entry", "--strip-all", "--export=run", "--export-memory",
                "-z", "stack-size=1048576", "driver.o", kernel, ...libraries, "-o", "chrome.wasm");
        }

        if (route === "nepl-llvm" || route === "nepl-direct") {
            const common = ["--profile", "release", "--stdlib-root", join(root, "stdlib")];
            detail.cli = digest(cli);
            if (process.env.NEPL_ARRAY_REUSE_NATIVE === "1") {
                // 両経路を一度に作るとき、Windows の実行ファイルと中間表現は同じバイト列を使う。
                const sibling = resolve(dir, "../nepl-llvm");
                const built = JSON.parse(readFileSync(join(sibling, "build.json"), "utf8"));
                assert.equal(built.program, inputs.program);
                assert.equal(built.driver, inputs.driver);
                assert.equal(built.detail.cli, detail.cli);
                for (const file of ["kernel.ll", nativeName]) copyFileSync(join(sibling, file), product(file));
                assert.equal(digest(product("kernel.ll")), built.detail.llvm);
                assert.equal(digest(product(nativeName)), built.outputs.find((f: { file: string }) => f.file === nativeName).sha256);
                detail.nativeBuild = "../nepl-llvm/build.json";
            } else {
                produce(cli, ...common, "-i", source, "--target", "llvm-windows", "--emit", "llvm",
                    "--llvm-library", "-o", "kernel");
                windows("kernel.ll");
            }
            detail.llvm = digest(product("kernel.ll"));
            if (route === "nepl-llvm") {
                // Windows 用と同じ IR に対し、Clang の出力対象だけを Wasm に切り替える。
                produce(clang, "--target=" + wasm, "-O3", "-mbulk-memory", "-Wno-override-module",
                    "-c", "kernel.ll", "-o", "kernel.o");
                browser("kernel.o");
            } else {
                const text = directProgram(readFileSync(source, "utf8"));
                writeFileSync(product("direct.nepl"), text, "utf8");
                detail.direct = hash(text);
                produce(cli, ...common, "-i", "direct.nepl", "--target", "core", "--emit", "wasm", "-o", "chrome");
            }
        } else if (route === "c") {
            assert.ok(process.env.WASI_SYSROOT, "set WASI_SYSROOT to the wasi-sdk sysroot");
            const sysroot = resolve(process.env.WASI_SYSROOT);
            const libc = join(sysroot, "lib/wasm32-wasip1/libc.a");
            windows(source);
            produce(clang, "--target=wasm32-wasip1", "--sysroot=" + sysroot, "-O3", "-c", source, "-o", "kernel.o");
            browser("kernel.o", libc);
            detail.libc = digest(libc);
        } else {
            const common = ["--edition=2021", "--crate-type=staticlib", "-Copt-level=3", "-Ccodegen-units=1",
                "-Cpanic=abort", "--color=never", source];
            const notes = produce(rustc, "--target=" + host, ...common, "--print=native-static-libs", "-o", "kernel.lib");
            const flags = notes.match(/native-static-libs:[ \t]*([^\r\n]*)/);
            assert.ok(flags, "rustc did not report the Windows system libraries");
            // rustc が要求するライブラリの順序と重複を保つ。
            windows("kernel.lib", ...flags[1].trim().split(/\s+/).filter(Boolean));
            produce(rustc, "--target=" + wasm, ...common, "-o", "kernel.a");
            browser("kernel.a");
        }

        const module = new WebAssembly.Module(readFileSync(product("chrome.wasm")));
        const imports = WebAssembly.Module.imports(module);
        assert.deepEqual(imports, [], "unexpected Wasm imports");
        // NEPL が直接生成する Wasm では #entry に選んだ関数を main としても公開する。
        detail.wasmEntry = route === "nepl-direct" ? "main" : "run";
        const entry = new WebAssembly.Instance(module).exports[detail.wasmEntry];
        assert.ok(typeof entry === "function", "missing Wasm export " + detail.wasmEntry);
        assert.equal(entry.length, 3);
        return {
            detail, imports, commands, rustc: rustVersion, clang: version(clang, "--version").split(/\r?\n/)[0],
            lld: lld ? version(lld, "-flavor", "wasm", "--version") : undefined,
        };
    }

    await benchmark(cases, inputs, build);
}

const worker = process.env.NEPL_ARRAY_ROUTE;
if (worker) {
    const route = variants.find(v => v === worker);
    assert.ok(route, usage);
    await run(route);
} else {
    dispatch();
}

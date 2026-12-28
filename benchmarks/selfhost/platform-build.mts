import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const { programs }: import("./inputs.cts").Examples = require("./inputs.cts");
const { header, examples }: import("../../nodesrc/higher_order_cases.cts").HigherOrderCases =
    require("../../nodesrc/higher_order_cases.cts");
const { invoke }: import("../../nodesrc/compiler_stdio.cts").CompilerStdio = require("../../nodesrc/compiler_stdio.cts");
const root = fileURLToPath(new URL("../../", import.meta.url));
const cli = resolve(process.env.NEPL_CLI || join(root, "target/release/nepl-cli.exe"));
const clang = process.env.CLANG || "clang";

type Input = { name: string; source: string; values: readonly (readonly [number, number])[] };

function inputs(): Input[] {
    const first = (["fibonacci", "squares"] as const).map(name => {
        const { source, inputs, expected } = programs[name];
        return { name, source, values: inputs.map((x, i) => [x, expected[i]] as const) };
    });
    const functions = Object.entries(examples).map(([name, example]) =>
        ({ name, source: header + example.body, values: example.values }));
    return [...first, ...functions];
}

export function identify(file: string) {
    const data = readFileSync(file);
    return { bytes: data.length, sha256: createHash("sha256").update(data).digest("hex") };
}

// 参照用の CLI から受け取った Wasm を独立に実行し、各入力の期待値を先に照合する。
function prepare(dir: string, compiler: WebAssembly.Module) {
    const lines = [
        "#entry run", "#target core", "#no_prelude",
        '#import "core/math/i32/arith" as { add }', '#import "./compilation" as { verify }', "",
        "pub fn run %impure fn void i32 \\void:", "    let mut passed 0",
    ];
    const cases = inputs().map(({ name, source, values }) => {
        const { bytes, status, diagnostic } = invoke(compiler, source);
        assert.equal(status, 0, name + " " + diagnostic);
        assert.equal(diagnostic, "", name);
        const module = new WebAssembly.Module(bytes);
        assert.deepEqual(WebAssembly.Module.imports(module), []);
        const main = new WebAssembly.Instance(module).exports.main as (x: number) => number;
        assert.equal(main.length, 1);
        for (const [x, expected] of values) assert.equal(main(x), expected, name);
        const artifact = join(dir, "reference-" + name + ".wasm");
        writeFileSync(artifact, bytes);
        lines.push(`    set passed add passed verify ${JSON.stringify(source)} "${bytes.toString("hex")}"`);
        return { name, values, input_bytes: Buffer.byteLength(source), wasm: identify(artifact) };
    });
    lines.push("    passed", "");
    const source = lines.join("\n");
    assert.doesNotMatch(source, /[()]/);
    copyFileSync(join(root, "benchmarks/selfhost/kernel.nepl"), join(dir, "compilation.nepl"));
    writeFileSync(join(dir, "program.nepl"), source);
    return cases;
}

export function build(dir: string, supplied: string | undefined, prepareOnly: boolean) {
    mkdirSync(dir, { recursive: true });
    assert.notEqual(realpathSync(dir), realpathSync(join(root, "benchmarks/selfhost")));
    const stages: { tool: string; args: string[]; ms: number }[] = [];
    function produce(tool: string, args: string[]) {
        const begin = performance.now();
        execFileSync(tool, args, { cwd: root, stdio: "inherit", windowsHide: true });
        stages.push({ tool, args, ms: performance.now() - begin });
    }
    const base = ["--profile", "release", "--stdlib-root", join(root, "stdlib")];
    const neplc = supplied ? resolve(supplied) : join(dir, "neplc.wasm");
    if (!supplied) {
        produce(cli, [...base, "-i", join(root, "examples/compiler/neplc.nepl"), "--target", "std",
            "--emit", "wasm", "-o", join(dir, "neplc")]);
    }
    const cases = prepare(dir, new WebAssembly.Module(readFileSync(neplc)));
    const entry = join(dir, "program.nepl");
    const prepared = {
        reference: identify(neplc), supplied: Boolean(supplied), source: identify(entry),
        kernel: identify(join(dir, "compilation.nepl")), cases,
    };
    writeFileSync(join(dir, "inputs.json"), JSON.stringify(prepared, null, 2) + "\n");
    if (prepareOnly) return;

    const output = join(dir, "compiler");
    assert.notEqual(neplc, output + ".wasm");
    const common = [...base, "-i", entry, "-o", output];
    produce(cli, [...common, "--target", "core", "--emit", "wasm"]);
    produce(cli, [...common, "--target", "llvm-windows", "--emit", "llvm", "--llvm-library"]);
    produce(clang, ["--target=x86_64-pc-windows-msvc", "-O3", output + ".ll", join(root, "benchmarks/native-runner.c"),
        "-o", output + ".exe"]);
    const metadata = {
        ...prepared, stages, cli: identify(cli),
        clang: execFileSync(clang, ["--version"], { encoding: "utf8", windowsHide: true }).split(/\r?\n/)[0],
        native: identify(output + ".exe"), wasm: identify(output + ".wasm"), llvm: identify(output + ".ll"),
    };
    writeFileSync(join(dir, "build.json"), JSON.stringify(metadata, null, 2) + "\n");
}

export function load(dir: string) {
    assert.ok(existsSync(join(dir, "build.json")), "先に build を実行する必要がある。");
    const metadata = JSON.parse(readFileSync(join(dir, "build.json"), "utf8"));
    assert.deepEqual(identify(join(dir, "program.nepl")), metadata.source);
    assert.deepEqual(identify(join(dir, "compilation.nepl")), metadata.kernel);
    assert.deepEqual(identify(join(dir, "compiler.wasm")), metadata.wasm);
    assert.deepEqual(identify(join(dir, "compiler.exe")), metadata.native);
    assert.ok(metadata.cases.length > 0);
    return metadata;
}

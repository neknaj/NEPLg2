// TypeScript の JavaScript 版で Web 版のソース全体を毎回読み直し、型検査と出力までを比較する。
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import type { Page } from "../web/node_modules/playwright-core/index.d.ts";

const here = fileURLToPath(new URL("../", import.meta.url));
const root = existsSync(join(here, "web/tsconfig.json")) ? here : process.cwd();
const web = join(root, "web");
const { chromium }: typeof import("../web/node_modules/playwright-core/index.d.ts") =
    createRequire(join(web, "package.json"))("playwright-core");
const { values, positionals } = parseArgs({
    allowPositionals: true, options: { rounds: { type: "string" } },
});
const [destination] = positionals;
assert.ok(positionals.length === 1 && destination.endsWith(".json"),
    "node benchmarks/typescript-browser.mts OUT.json [--rounds 4]");
const rounds = Number(values.rounds ?? process.env.NEPL_BENCH_ROUNDS ?? 4);
assert.ok(Number.isSafeInteger(rounds) && rounds >= 0);
mkdirSync(dirname(resolve(destination)), { recursive: true });

const lib = resolve(process.env.TYPESCRIPT_ROOT || join(web, "node_modules/typescript"), "lib");
assert.ok(existsSync(join(lib, "typescript.js")), "set TYPESCRIPT_ROOT to a TypeScript package with lib/typescript.js");
const bytes = readFileSync(join(lib, "typescript.js"));
const compiler = bytes.toString("utf8");
assert.ok(Buffer.from(compiler).equals(bytes), "expected UTF-8 compiler source");
const hash = (value: string | Buffer) => createHash("sha256").update(value).digest("hex");
const files: Record<string, string> = {};
const read = (name: string) => readFileSync(name, "utf8");
function sources(dir: string) {
    for (const item of readdirSync(join(web, dir), { withFileTypes: true })) {
        const file = dir + "/" + item.name;
        if (item.isDirectory()) sources(file);
        else if (file.endsWith(".ts") && !file.endsWith(".spec.ts")) files["/web/" + file] = read(join(web, file));
    }
}
sources("src");
const roots = Object.keys(files).sort();
for (const file of readdirSync(lib).sort()) {
    if (/^lib(?:\..+)?\.d\.ts$/.test(file)) files["/lib/" + file] = read(join(lib, file));
}
for (const name of ["xterm", "addon-fit", "addon-unicode-graphemes"]) {
    const dir = "node_modules/@xterm/" + name + "/";
    const meta = read(join(web, dir, "package.json"));
    files["/web/" + dir + "package.json"] = meta;
    const entry = JSON.parse(meta).types;
    files["/web/" + dir + entry] = read(join(web, dir, entry));
}
const config = JSON.parse(read(join(web, "tsconfig.json"))).compilerOptions;
const editFile = "/web/src/gui-preview/window-manager.ts";
const marker = "const MIN_WINDOW_WIDTH = 160;";
assert.equal(files[editFile].split(marker).length, 2);
const input = JSON.stringify({ roots, files, config, editFile, marker });

// TypeScript の配布版は実行時に指定するため、使用する Compiler API の範囲だけを宣言する。
type Source = { fileName: string };
type Diagnostic = {
    file?: Source, code: number, category: number, start?: number, length?: number,
    messageText: unknown, relatedInformation?: Diagnostic[],
};
type Program = {
    emit(): { emitSkipped: boolean, diagnostics: Diagnostic[] };
    getSourceFiles(): Source[];
};
type Compiler = {
    version: string;
    convertCompilerOptionsFromJson(raw: object, base: string): { options: object, errors: Diagnostic[] };
    createSourceFile(name: string, text: string, target: unknown): Source;
    createProgram(roots: string[], options: object, host: object): Program;
    getPreEmitDiagnostics(program: Program): Diagnostic[];
    getDefaultLibFileName(options: object): string;
};

// この関数の本体を両環境で共有する。コンパイラへ OS のファイルシステムを公開しない。
function prepare(code: string, data: string) {
    const pkg = { exports: {} as Compiler };
    new Function("module", "require", "process", code)(pkg, undefined, undefined);
    const ts = pkg.exports;
    const { roots, files, config, editFile, marker } = JSON.parse(data) as {
        roots: string[], files: Record<string, string>, config: object, editFile: string, marker: string,
    };
    const original = files[editFile];
    const { options, errors } = ts.convertCompilerOptionsFromJson(config, "/web");
    if (errors.length) throw new Error("invalid tsconfig " + JSON.stringify(errors));
    function diagnostic(d: Diagnostic): object {
        return {
            file: d.file?.fileName ?? null, code: d.code, category: d.category,
            start: d.start ?? null, length: d.length ?? null, message: d.messageText,
            related: (d.relatedInformation ?? []).map(diagnostic),
        };
    }
    function run(line: string) {
        files[editFile] = original.replace(marker, line);
        const output: Record<string, string> = {};
        const host = {
            getCurrentDirectory: () => "/web",
            getCanonicalFileName: (name: string) => name,
            getNewLine: () => "\n",
            useCaseSensitiveFileNames: () => true,
            getDefaultLibLocation: () => "/lib",
            getDefaultLibFileName: () => "/lib/" + ts.getDefaultLibFileName(options),
            fileExists: (name: string) => Object.hasOwn(files, name),
            readFile: (name: string) => files[name],
            getSourceFile(name: string, target: unknown) {
                if (Object.hasOwn(files, name)) return ts.createSourceFile(name, files[name], target);
            },
            writeFile(name: string, text: string) { output[name] = text; },
        };
        // Program、SourceFile、型検査結果を前回から引き継がない。
        const start = globalThis.performance.now();
        const program = ts.createProgram(roots, options, host);
        const created = globalThis.performance.now();
        const diagnostics = ts.getPreEmitDiagnostics(program);
        const checked = globalThis.performance.now();
        const emit = program.emit();
        const end = globalThis.performance.now();
        if (emit.emitSkipped) throw new Error("emit skipped");
        return {
            times: { ms: end - start, programMs: created - start, checkMs: checked - created, emitMs: end - checked },
            loaded: program.getSourceFiles().map(file => file.fileName).sort(),
            diagnostics: [...diagnostics, ...emit.diagnostics].map(diagnostic),
            output,
        };
    }
    return { version: ts.version, run };
}

type Runner = ReturnType<typeof prepare>;
type Result = ReturnType<Runner["run"]>;
type Sample = {
    round: number, line: string, order: string[], loadedFiles: number, outputs: number,
    outputBytes: number, sha256: string, node: Result["times"], chrome: Result["times"],
};
declare global {
    interface Window { tsBenchmark: Runner }
}
async function setup(page: Page) {
    const url = "https://benchmark.invalid/";
    await page.route("**/*", route => route.request().url() === url ? route.fulfill({
        contentType: "text/html; charset=utf-8",
        headers: { "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "require-corp" },
        body: "<!doctype html><title>TypeScript benchmark</title>",
    }) : route.abort());
    await page.goto(url);
    const info = await page.evaluate(async ({ code, data, source }) => {
        async function digest(text: string) {
            const hash = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
            return Array.from(new Uint8Array(hash), b => b.toString(16).padStart(2, "0")).join("");
        }
        const install = new Function("return (" + source + ")")() as typeof prepare;
        window.tsBenchmark = install(code, data);
        return { version: window.tsBenchmark.version, compiler: await digest(code), input: await digest(data) };
    }, { code: compiler, data: input, source: prepare.toString() });
    assert.equal(info.compiler, hash(bytes), "compiler bytes");
    assert.equal(info.input, hash(input), "input bytes");
    return info;
}

const node = prepare(compiler, input);
const browser = await chromium.launch(process.env.CHROME_PATH
    ? { executablePath: process.env.CHROME_PATH } : { channel: "chrome" });
try {
    const page = await browser.newPage();
    const info = await setup(page);
    assert.equal(info.version, node.version);
    const cdp = await browser.newBrowserCDPSession();
    const { product, jsVersion } = await cdp.send("Browser.getVersion");
    const versions = { node: process.versions.node, v8: process.versions.v8, chrome: product, chromeV8: jsVersion };
    const project = {
        sources: roots.length, sourceBytes: roots.reduce((sum, file) => sum + Buffer.byteLength(files[file]), 0),
        noCheck: roots.filter(file => /^\s*\/\/\s*@ts-nocheck/m.test(files[file])).length,
        compilerBytes: bytes.length, ...info, config, editFile,
    };
    const start = new Date();
    const samples: Sample[] = [];
    const seen = new Set<string>();
    for (let round = -1; round <= rounds; ++round) {
        // 最後の型不一致は診断の照合だけに用いる。
        const invalid = round === rounds;
        const line = invalid ? 'const MIN_WINDOW_WIDTH: number = "160";'
            : "const MIN_WINDOW_WIDTH = " + (161 + round) + ";";
        const results = {} as Record<string, Result>;
        const order = round % 2 === 0 ? ["chrome", "node"] : ["node", "chrome"];
        for (const runtime of order) {
            results[runtime] = runtime === "node" ? node.run(line)
                : await page.evaluate(line => window.tsBenchmark.run(line), line);
        }
        const { loaded, diagnostics, output } = results.node;
        assert.deepEqual(results.chrome.loaded, loaded);
        assert.deepEqual(results.chrome.diagnostics, diagnostics);
        assert.ok(loaded.includes("/lib/lib.dom.d.ts") && loaded.includes("/lib/lib.es2022.d.ts"));
        const names = Object.keys(output).sort();
        assert.deepEqual(Object.keys(results.chrome.output).sort(), names);
        for (const name of names) assert.ok(output[name] === results.chrome.output[name], "different output " + name);
        assert.equal(names.filter(file => file.endsWith(".js")).length, roots.filter(file => !file.endsWith(".d.ts")).length);
        const edited = names.find(name => name.endsWith("/gui-preview/window-manager.js"));
        assert.ok(edited && output[edited].includes(line.replace(": number", "")), "edited constant was not emitted");
        const sha256 = hash(JSON.stringify(names.map(name => [name, output[name]])));
        assert.ok(!seen.has(sha256), "the input change must alter emitted JavaScript");
        seen.add(sha256);
        if (invalid) {
            assert.ok(diagnostics.some(d => "code" in d && d.code === 2322), "missing TS2322");
            writeFileSync(destination, JSON.stringify({
                start, end: new Date(), platform: process.platform, arch: process.arch, versions, project, unit: "ms",
                rounds, firstRound: -1, samples, diagnosticCheck: { line, diagnostics, sha256 },
            }, null, 2) + "\n");
        } else {
            assert.deepEqual(diagnostics, [], "unexpected project diagnostics " + JSON.stringify(diagnostics.slice(0, 4)));
            const outputBytes = names.reduce((sum, name) => sum + Buffer.byteLength(output[name]), 0);
            samples.push({
                round, line, order, loadedFiles: loaded.length, outputs: names.length, outputBytes, sha256,
                node: results.node.times, chrome: results.chrome.times,
            });
            console.log(round, "node", results.node.times.ms.toFixed(2), "chrome", results.chrome.times.ms.toFixed(2));
        }
    }
} finally {
    await browser.close();
}

// Chrome で同梱のコンパイラを初期化し、新規セッションと編集時の再利用を分けて測定する。
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { cpus, release } from "node:os";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import type { Browser, Page } from "../../web/node_modules/playwright-core/index.d.ts";

const here = fileURLToPath(new URL("../../", import.meta.url));
const root = existsSync(join(here, "web/package.json")) ? here : process.cwd();
const web = createRequire(join(root, "web/package.json"));
const { chromium }: typeof import("../../web/node_modules/playwright-core/index.d.ts") = web("playwright-core");
const { findCompilerDistDir }: {
    findCompilerDistDir: (dirs: string[]) => null | {
        distDir: string, pair: { jsPath: string, wasmPath: string, jsFile: string, wasmFile: string },
    },
} = web("../nodesrc/compiler_loader.js");

type Phase = "first" | "fresh" | "edit" | "repeat";
type Session = {
    compile_source_with_vfs_and_profile(path: string, source: string, vfs: object, profile: string): Uint8Array<ArrayBuffer>,
    loader_cache_stats_json(): string,
    free(): void,
};
type Compiler = {
    default(options: { module_or_path: string }): Promise<unknown>,
    CompilerSession: new () => Session,
};

const args = process.argv.slice(2).filter(arg => arg !== "--verify");
assert.equal(args.length, 4, "node benchmarks/compiler/browser.mts DIST ENTRY.nepl EDIT.nepl OUTPUT_DIR");
const [dist, entry, edit, dir] = args.map(arg => resolve(arg));
const rounds = Number(process.env.NEPL_BENCH_ROUNDS ?? 3);
assert.ok(Number.isSafeInteger(rounds) && rounds >= 1, "NEPL_BENCH_ROUNDS must be a positive integer");
const entryPath = "/virtual/benchmark.nepl";
const profile = "release";
const origin = "https://benchmark.invalid/";

function describe(file: string, bytes: Buffer) {
    return { file: basename(file), bytes: bytes.length, sha256: createHash("sha256").update(bytes).digest("hex") };
}

function input(path: string) {
    const bytes = readFileSync(path);
    const source = bytes.toString("utf8");
    assert.ok(Buffer.from(source).equals(bytes), "Invalid UTF-8 in " + path);
    return { source, meta: describe(path, bytes) };
}

// 一つの Unicode スカラー値の追加、削除、置換を区別する。改行や BOM も入力の一部である。
function editKind(a: string, b: string) {
    const width = (s: string, i: number) => (s.codePointAt(i) ?? 0) > 0xffff ? 2 : 1;
    let i = 0;
    while (i < a.length && a.codePointAt(i) === b.codePointAt(i)) i += width(a, i);
    assert.ok(i < a.length || i < b.length, "ENTRY and EDIT are identical");
    const nextA = a.slice(i + width(a, i));
    const nextB = b.slice(i + width(b, i));
    if (i < a.length && nextA === b.slice(i)) return "delete";
    if (i < b.length && nextB === a.slice(i)) return "insert";
    assert.ok(i < a.length && i < b.length && nextA === nextB, "EDIT must change one Unicode scalar");
    return "replace";
}

async function environment(browser: Browser) {
    const cdp = await browser.newBrowserCDPSession();
    const { product, jsVersion, userAgent } = await cdp.send("Browser.getVersion");
    const { processInfo } = await cdp.send("SystemInfo.getProcessInfo");
    await cdp.detach();
    const processes = [
        { type: "node", id: process.pid },
        ...processInfo.filter(p => /^(browser|renderer)$/i.test(p.type)),
    ];
    const masks = new Map<number, string>();
    if (process.platform === "win32") {
        const ids = processes.map(p => p.id);
        assert.ok(ids.every(id => Number.isSafeInteger(id) && id > 0));
        const command = [
            "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)",
            "Get-Process -Id " + ids.join(",") + " -ErrorAction SilentlyContinue | ForEach-Object {",
            "    if ($null -ne $_.ProcessorAffinity) { '{0} 0x{1:x}' -f $_.Id, $_.ProcessorAffinity.ToInt64() }",
            "}",
        ].join("\n");
        const output = execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", command],
            { encoding: "utf8", windowsHide: true });
        for (const line of output.trim().split(/\r?\n/)) {
            const [id, mask] = line.split(" ");
            if (mask) masks.set(Number(id), mask);
        }
    }
    const affinity = processes.map(p => ({ type: p.type, pid: p.id, mask: masks.get(p.id) ?? null }));
    const expected = process.env.NEPL_BENCH_AFFINITY;
    if (expected) {
        assert.match(expected, /^0x[0-9a-f]+$/i);
        assert.ok(affinity.some(p => p.type.toLowerCase() === "renderer"), "Chrome renderer PID missing");
        for (const p of affinity) {
            assert.ok(p.mask && BigInt(p.mask) === BigInt(expected), "Unexpected CPU affinity " + JSON.stringify(p));
        }
    }
    return { product, jsVersion, userAgent, affinity };
}

// Trunk が同じハッシュで配置した JavaScript と Wasm だけを同一オリジンから提供する。
async function prepare(page: Page) {
    const found = findCompilerDistDir([dist, join(dist, "web/dist"), join(dist, "dist")]);
    assert.ok(found, "Missing matching nepl-web-*.js and *_bg.wasm in " + dist);
    const { jsPath, wasmPath, jsFile, wasmFile } = found.pair;
    const js = readFileSync(jsPath);
    const wasm = readFileSync(wasmPath);
    const script = new URL(jsFile, origin).href;
    const binary = new URL(wasmFile, origin).href;
    await page.route("**/*", route => {
        const url = route.request().url();
        if (url === origin) return route.fulfill({
            contentType: "text/html; charset=utf-8",
            headers: { "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "require-corp" },
            body: "<!doctype html><title>NEPL compiler benchmark</title>",
        });
        if (url === script) return route.fulfill({ contentType: "text/javascript; charset=utf-8", body: js });
        if (url === binary) return route.fulfill({ contentType: "application/wasm", body: wasm });
        return route.abort();
    });
    await page.goto(origin);
    return { script, binary, compiler: { js: describe(jsFile, js), wasm: describe(wasmFile, wasm) } };
}

const initial = input(entry);
const edited = input(edit);
const change = editKind(initial.source, edited.source);
const start = new Date().toISOString();
const browser = await chromium.launch(process.env.CHROME_PATH
    ? { executablePath: process.env.CHROME_PATH } : { channel: "chrome" });
try {
    const page = await browser.newPage({ serviceWorkers: "block" });
    const { script, binary, compiler } = await prepare(page);
    const measured = await page.evaluateHandle(async ({ script, binary, entryPath, profile, rounds, source, edited }) => {
        if (!globalThis.crossOriginIsolated) throw new Error("Chrome requires cross-origin isolation");
        const bindings: Compiler = await import(script);
        await bindings.default({ module_or_path: binary });
        const samples: { phase: Phase, ms: number, code: Uint8Array<ArrayBuffer>, stats: string }[] = [];
        function measure(session: Session, phase: Phase, text: string) {
            const vfs = {};
            const begin = performance.now();
            const code = session.compile_source_with_vfs_and_profile(entryPath, text, vfs, profile);
            const ms = performance.now() - begin;
            samples.push({ phase, ms, code, stats: session.loader_cache_stats_json() });
        }
        for (let index = 0; index <= rounds; ++index) {
            const session = new bindings.CompilerSession();
            measure(session, index === 0 ? "first" : "fresh", source);
            if (index === rounds) {
                measure(session, "edit", edited);
                measure(session, "repeat", edited);
            }
            session.free();
        }

        // 編集後の結果を独立に生成し、キャッシュに以前の出力が残る場合を検出する。
        const clean = new bindings.CompilerSession();
        const reference = clean.compile_source_with_vfs_and_profile(entryPath, edited, {}, profile);
        clean.free();
        const outputs = [...samples.map(s => s.code), reference];
        for (const [index, code] of outputs.entries()) {
            if (!WebAssembly.validate(code)) throw new Error("Invalid Wasm output " + index);
        }
        return {
            outputs,
            samples: samples.map(({ phase, ms, code, stats }) => ({
                phase, ms, bytes: code.length, stats: JSON.parse(stats),
            })),
            isolated: globalThis.crossOriginIsolated,
        };
    }, { script, binary, entryPath, profile, rounds, source: initial.source, edited: edited.source });

    // すべての計測終了後に、生成物を分割して DevTools Protocol 経由で転送する。
    const { samples, isolated, lengths } = await measured.evaluate(data => ({
        samples: data.samples, isolated: data.isolated, lengths: data.outputs.map(bytes => bytes.length),
    }));
    async function download(index: number) {
        const data = Buffer.alloc(lengths[index]);
        let offset = 0;
        while (offset < data.length) {
            const encoded = await measured.evaluate(({ outputs }, { index, offset }) => {
                const part = outputs[index].subarray(offset, offset + 3 * 1024 * 1024);
                let text = "";
                for (let i = 0; i < part.length; i += 24576) {
                    text += btoa(String.fromCharCode(...part.subarray(i, i + 24576)));
                }
                return text;
            }, { index, offset });
            const chunk = Buffer.from(encoded, "base64");
            assert.equal(chunk.length, Math.min(data.length - offset, 3 * 1024 * 1024));
            offset += chunk.copy(data, offset);
        }
        assert.ok(WebAssembly.validate(data), "Invalid transferred Wasm output " + index);
        return data;
    }

    const system = await environment(browser);
    assert.equal(samples.length, rounds + 3);
    const first = await download(0);
    const clean = await download(samples.length);
    const outputs = [];
    mkdirSync(dir, { recursive: true });
    for (const [index, sample] of samples.entries()) {
        const phase = index === 0 ? "first" : index <= rounds ? "fresh" : index === rounds + 1 ? "edit" : "repeat";
        assert.equal(sample.phase, phase);
        assert.ok(Number.isFinite(sample.ms) && sample.ms >= 0);
        const bytes = index === 0 ? first : await download(index);
        assert.equal(bytes.length, sample.bytes);
        assert.ok(bytes.equals(index <= rounds ? first : clean), "Wasm mismatch in " + phase + " " + index);
        const file = index + ".wasm";
        writeFileSync(join(dir, file), bytes);
        outputs.push(describe(file, bytes));
    }
    await measured.dispose();
    writeFileSync(join(dir, "result.json"), JSON.stringify({
        start, end: new Date().toISOString(), node: process.version, playwright: web("playwright-core/package.json").version,
        platform: process.platform, release: release(), arch: process.arch, cpu: cpus()[0]?.model,
        system, crossOriginIsolated: isolated, entry_path: entryPath, profile, rounds,
        compiler, inputs: { entry: initial.meta, edit: edited.meta, change }, outputs, samples,
    }, null, 2) + "\n");
} finally {
    await browser.close();
}

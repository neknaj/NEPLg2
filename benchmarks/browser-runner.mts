// ネイティブと Chrome の同じ計算を交互に実行する。起動、初回、予備実行、反復を区別する。
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { cpus, release } from "node:os";
import { join, resolve } from "node:path";
import { performance } from "node:perf_hooks";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import type { Browser, Page } from "../web/node_modules/playwright-core/index.d.ts";

export const here = fileURLToPath(new URL("./", import.meta.url));
export const root = existsSync(join(here, "../web/package.json")) ? resolve(here, "..") : process.cwd();
const web = createRequire(join(root, "web/package.json"));
const [mode, directory, ...selected] = process.argv.slice(2);
assert.ok(["build", "verify", "measure"].includes(mode) && directory,
    "node " + process.argv[1] + " build|verify|measure <output-directory> [cases...]");
export const dir = resolve(directory);
export const product = (file: string) => join(dir, file);
export const nativeName = process.platform === "win32" ? "native.exe" : "native";
export type Case = {
    name: string, kernel: number, n: number, count: number, expected: number, output?: number[],
};
type Runner = "native" | "chrome";
type Sample = {
    runner: Runner, phase: "first" | "warmup" | "repeat", round: number,
    count: number, sum: number, elapsedMs: number, msPerCall: number,
};
const rounds = mode === "measure" ? Number(process.env.NEPL_BENCH_ROUNDS ?? 8) : 0;
const warmup = mode === "measure" ? Number(process.env.NEPL_BENCH_WARMUP ?? 2) : 0;
assert.ok(Number.isSafeInteger(rounds) && (mode !== "measure" || rounds >= 1));
assert.ok(Number.isSafeInteger(warmup) && warmup >= 0);
assert.ok(!selected.length || mode !== "build");
assert.equal(new Set(selected).size, selected.length);

export function hash(data: string | Buffer) {
    return createHash("sha256").update(data).digest("hex");
}
function save(file: string, value: unknown) {
    writeFileSync(product(file), JSON.stringify(value, null, 2) + "\n");
}

function outputs() {
    return [nativeName, "chrome.wasm"].map(file => {
        const data = readFileSync(product(file));
        return { file, bytes: data.length, sha256: hash(data) };
    });
}

// 起動から最初の応答までを記録する。計算ごとの値はネイティブの子プロセス内で測る。
async function startNative() {
    const start = performance.now();
    const child = spawn(product(nativeName), [], { stdio: ["pipe", "pipe", "inherit"], windowsHide: true });
    const exited = once(child, "close");
    const rows = createInterface({ input: child.stdout, crlfDelay: Infinity })[Symbol.asyncIterator]();
    async function next() {
        const row = await rows.next();
        assert.ok(!row.done, "native runner stopped before replying");
        return row.value;
    }
    try {
        assert.equal(await next(), "ready");
        const spawnToReadyMs = performance.now() - start;
        assert.ok(child.pid);
        return {
            pid: child.pid, spawnToReadyMs,
            async call(c: Case, count: number) {
                child.stdin.write([c.kernel, c.n, count].join(" ") + "\n");
                const [sum, ns, ...output] = (await next()).split(" ").map(Number);
                return { sum, output, elapsedMs: ns / 1e6 };
            },
            async close() {
                child.stdin.end();
                const [code] = await exited;
                assert.equal(code, 0);
            },
        };
    } catch (error) {
        child.stdin.end();
        await exited;
        throw error;
    }
}

// Chrome のレンダラーを含むプロセスの実際の CPU 割り当てを計測後に記録する。
async function environment(browser: Browser, nativePid: number) {
    const session = await browser.newBrowserCDPSession();
    const { product, jsVersion, userAgent } = await session.send("Browser.getVersion");
    const { processInfo } = await session.send("SystemInfo.getProcessInfo");
    const processes = [
        { type: "node", id: process.pid },
        { type: "native", id: nativePid },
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
        const text = execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", command],
            { encoding: "utf8", windowsHide: true });
        for (const line of text.trim().split(/\r?\n/)) {
            const [pid, mask] = line.split(" ");
            if (mask) masks.set(Number(pid), mask);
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

async function createInstance(page: Page, wasm: string) {
    // 外部への通信を使わずに、分離されたオリジンで performance.now を用いる。
    const url = "https://benchmark.invalid/";
    await page.route(url, route => route.fulfill({
        contentType: "text/html; charset=utf-8",
        headers: { "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "require-corp" },
        body: "<!doctype html><title>WebAssembly benchmark</title>",
    }));
    await page.goto(url);
    const pageReady = performance.now();
    const timings = await page.evaluate(text => {
        const bytes = Uint8Array.from(atob(text), ch => ch.charCodeAt(0));
        const start = globalThis.performance.now();
        const module = new WebAssembly.Module(bytes);
        const compileMs = globalThis.performance.now() - start;
        const imports = WebAssembly.Module.imports(module);
        if (imports.length) throw new Error("Unexpected Wasm imports " + JSON.stringify(imports));
        const compiled = globalThis.performance.now();
        const instance = new WebAssembly.Instance(module);
        const instantiateMs = globalThis.performance.now() - compiled;
        const run = instance.exports.run ?? instance.exports.main;
        if (typeof run !== "function") throw new Error("Wasm entry missing");
        Object.assign(globalThis, { benchmark: { ...instance.exports, run } });
        if (typeof instance.exports._initialize === "function") {
            const init = globalThis.performance.now();
            instance.exports._initialize();
            const initializeMs = globalThis.performance.now() - init;
            return { compileMs, instantiateMs, initializeMs, crossOriginIsolated: globalThis.crossOriginIsolated };
        }
        return { compileMs, instantiateMs, crossOriginIsolated: globalThis.crossOriginIsolated };
    }, wasm);
    return { pageReady, ...timings };
}

// 計時を終えてから、必要に応じて Wasm の線形メモリから結果の全要素を取り出す。
async function chromeCall(page: Page, c: Case, count: number) {
    return page.evaluate(({ kernel, n, count, size }) => {
        const { benchmark } = globalThis as unknown as { benchmark: {
            run: (kernel: number, n: number, count: number) => number,
            output: () => number, memory: WebAssembly.Memory,
        }};
        const run = benchmark.run;
        const start = globalThis.performance.now();
        const sum = run(kernel, n, count);
        const elapsedMs = globalThis.performance.now() - start;
        const output = size ? Array.from(new Int32Array(benchmark.memory.buffer, benchmark.output(), size)) : [];
        return { sum, elapsedMs, output };
    }, { kernel: c.kernel, n: c.n, count, size: c.output?.length ?? 0 });
}

function summary(samples: Sample[], runner: Runner) {
    const own = samples.filter(s => s.runner === runner);
    const times = own.filter(s => s.phase === "repeat").map(s => s.msPerCall).sort((a, b) => a - b);
    const mid = Math.floor(times.length / 2);
    const medianMs = times.length === 0 ? null
        : times.length % 2 ? times[mid] : (times[mid - 1] + times[mid]) / 2;
    return { firstMs: own[0].msPerCall, medianMs, minMs: times[0] ?? null, maxMs: times.at(-1) ?? null };
}

// 入力ごとにプロセスを起動し、その入力の初回、予備実行、反復を同じインスタンスで測る。
async function measureCase(c: Case, wasm: string) {
    const { chromium }: typeof import("../web/node_modules/playwright-core/index.d.ts") = web("playwright-core");
    const native = await startNative();
    try {
        const start = performance.now();
        const browser = await chromium.launch(process.env.CHROME_PATH
            ? { executablePath: process.env.CHROME_PATH } : { channel: "chrome" });
        const launched = performance.now();
        try {
            const page = await browser.newPage();
            const { pageReady, ...init } = await createInstance(page, wasm);
            const startup = {
                spawnToReadyMs: native.spawnToReadyMs, chromeLaunchMs: launched - start,
                pageReadyMs: pageReady - launched, ...init,
            };
            const samples: Sample[] = [];
            for (let i = 0; i <= warmup + rounds; i++) {
                const phase = i === 0 ? "first" : i <= warmup ? "warmup" : "repeat";
                const count = i === 0 ? 1 : c.count;
                const round = i <= warmup ? i : i - warmup;
                const order: Runner[] = round % 2 ? ["native", "chrome"] : ["chrome", "native"];
                for (const runner of order) {
                    const { sum, elapsedMs, output } = runner === "native"
                        ? await native.call(c, count) : await chromeCall(page, c, count);
                    assert.equal(sum, Math.imul(c.expected, count), c.name + " " + runner + " " + phase);
                    assert.deepEqual(output, c.output ?? [], c.name + " " + runner + " " + phase);
                    assert.ok(Number.isFinite(elapsedMs) && elapsedMs >= 0);
                    samples.push({ runner, phase, round, count, sum, elapsedMs, msPerCall: elapsedMs / count });
                }
            }
            const system = await environment(browser, native.pid);
            const stats = { native: summary(samples, "native"), chrome: summary(samples, "chrome") };
            return { ...c, startup, system, stats, samples };
        } finally {
            await browser.close();
        }
    } finally {
        await native.close();
    }
}

export async function benchmark(cases: Case[], inputs: Record<string, string>, build: () => object) {
    assert.ok(selected.every(name => cases.some(c => c.name === name)), "use " + cases.map(c => c.name).join(", "));
    if (mode === "build") {
        mkdirSync(dir, { recursive: true });
        save("build.json", { ...build(), ...inputs, outputs: outputs() });
        console.log("Built native and Wasm in", dir);
        return;
    }
    const manifest = JSON.parse(readFileSync(product("build.json"), "utf8"));
    for (const [key, value] of Object.entries(inputs)) {
        assert.equal(manifest[key], value, "Rebuild after changing " + key);
    }
    assert.deepEqual(manifest.outputs, outputs(), "Rebuild before using different binaries");
    const wasm = readFileSync(product("chrome.wasm")).toString("base64");
    const start = new Date().toISOString();
    const results = [];
    for (const c of cases) {
        if (selected.length && !selected.includes(c.name)) continue;
        const result = await measureCase(c, wasm);
        results.push(result);
        console.log(c.name, "OK", c.expected, result.stats);
    }
    save(mode + ".json", {
        start, end: new Date().toISOString(), node: process.version, playwright: web("playwright-core/package.json").version,
        platform: process.platform, release: release(), arch: process.arch, cpu: cpus()[0]?.model,
        build: manifest, rounds, warmup, results,
    });
}

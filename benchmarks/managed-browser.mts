import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, extname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { parseArgs } from "node:util";
import { createRequire } from "node:module";
const requireWeb = createRequire(new URL("../web/package.json", import.meta.url));
const { chromium }: typeof import("../web/node_modules/playwright-core/index.d.ts") = requireWeb("playwright-core");

// 例　node benchmarks/managed-browser.mts tmp/managed.json --language both --rounds 4 fib f7
// 例　node benchmarks/managed-browser.mts tmp/array.json --array --language js --rounds 4 f7 f10
const { values, positionals } = parseArgs({
    options: {
        language: { type: "string", default: "both" }, rounds: { type: "string", default: "4" },
        array: { type: "boolean", default: false },
    },
    allowPositionals: true,
});
const [destination, ...inputs] = positionals;
assert.ok(destination?.endsWith(".json"), "specify an output .json file");
const rounds = Number(values.rounds);
assert.ok(Number.isSafeInteger(rounds) && rounds >= 0, "expected a non-negative repeat count");
const languages: string[] = values.language === "both" ? ["js", "py"] : [values.language];
assert.ok(languages.every(lang => lang === "js" || lang === "py"), "use --language js, py or both");
const fixtures = new Map([
    ["fib", { n: 35, expected: 9227465 }],
    ["f7", { n: 7, expected: 29200 }],
    ["f10", { n: 10, expected: 9369126 }],
]);
if (values.array) fixtures.delete("fib");
if (!inputs.length) inputs.push(...(values.array ? ["f7"] : ["fib", "f7"]));
assert.ok(inputs.every(id => fixtures.has(id)) && new Set(inputs).size === inputs.length,
    "use " + [...fixtures.keys()].join(", ") + " once each");
mkdirSync(dirname(resolve(destination)), { recursive: true });
const pyRoot = process.env.PYODIDE_ROOT;
if (languages.includes("py")) {
    assert.ok(pyRoot && existsSync(join(pyRoot, "pyodide.js")), "set PYODIDE_ROOT to the directory containing pyodide.js");
}

// 表示用の呼び出しを取り除き、同じ関数定義と計時処理をホストと Chrome に渡す。
function body(file: string, output?: RegExp) {
    const text = readFileSync(new URL(file, import.meta.url), "utf8").replaceAll("\r\n", "\n");
    if (!output) return text;
    const source = text.replace(output, "");
    assert.notEqual(source, text, file);
    return source;
}
const jsSource = [
    '"use strict";',
    body("recursive-fibonacci/main.mjs", /export function run\(\) \{\n    return fib\(35\);\n\}\s*$/),
    values.array ? body("fannkuch-array/main.cjs", /module\.exports = \{ fannkuch \};\s*$/)
        : body("fannkuch-redux/main.cjs", /console\.log\(fannkuch\(7\)\);\s*$/),
    "return (n) => {",
    "    const fn = n === 35 ? fib : fannkuch;",
    "    const start = performance.now();",
    "    const result = fn(n);",
    "    const ms = performance.now() - start;",
    "    return { ms, result };",
    "};",
].join("\n");
const pySource = [
    "import json, sys, time",
    body("recursive-fibonacci/main.py", /print\(fib\(35\)\)\s*$/),
    values.array ? body("fannkuch-array/main.py") : body("fannkuch-redux/main.py", /print\(fannkuch\(7\)\)\s*$/),
    "def measure(n):",
    "    fn = fib if n == 35 else fannkuch",
    "    start = time.perf_counter_ns()",
    "    result = fn(n)",
    "    elapsed = time.perf_counter_ns() - start",
    "    return json.dumps(dict(ms=elapsed / 1e6, result=result))",
].join("\n");

type Timing = { ms: number, result: number };
type Sample = Timing & { suite: string, name: string, round: number };
type Pyodide = { version: string, runPython: (code: string) => string };
declare global {
    interface Window {
        loadPyodide: (options: { indexURL: string }) => Promise<Pyodide>;
        python: Pyodide;
        measureJS: (n: number) => Timing;
    }
}

// Python は 1 プロセスを維持し、計時を終えてから数値を 1 行ずつ受け取る。
async function startPython() {
    const code = pySource + "\nprint(sys.version)\nfor line in sys.stdin:\n    print(measure(int(line)))\n";
    const child = spawn(process.env.PYTHON || "python", ["-X", "utf8", "-u", "-c", code], {
        windowsHide: true, stdio: ["pipe", "pipe", "inherit"],
    });
    const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
    const closed = once(child, "close");
    async function receive() {
        const line = await lines.next();
        assert.ok(!line.done, "CPython terminated unexpectedly");
        return line.value;
    }
    return {
        receive,
        async measure(n: number): Promise<Timing> {
            child.stdin.write(n + "\n");
            return JSON.parse(await receive());
        },
        async close() {
            child.stdin.end();
            const [status] = await closed;
            assert.equal(status, 0, "CPython exit code");
        },
    };
}

// ループバックで Pyodide の実行用ファイルだけを配信する。分離したページで高精度タイマーを使う。
const mime = new Map([[".js", "text/javascript"], [".mjs", "text/javascript"], [".json", "application/json"],
    [".wasm", "application/wasm"], [".zip", "application/zip"]]);
const server = createServer((req, res) => {
    res.setHeader("Cross-Origin-Opener-Policy", "same-origin");
    res.setHeader("Cross-Origin-Embedder-Policy", "require-corp");
    const name = new URL(req.url!, "http://127.0.0.1").pathname.slice(1);
    if (!name) {
        res.setHeader("Content-Type", "text/html; charset=utf-8");
        res.end("<!doctype html><title>NEPL benchmarks</title>");
    } else if (pyRoot && /^(?:pyodide(?:\.asm)?\.(?:m?js|wasm)|pyodide-lock\.json|python_stdlib\.zip)$/.test(name)
               && existsSync(join(pyRoot, name))) {
        res.setHeader("Content-Type", mime.get(extname(name))!);
        res.end(readFileSync(join(pyRoot, name)));
    } else {
        res.writeHead(404).end();
    }
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const address = server.address();
assert.ok(address && typeof address === "object");
const url = "http://127.0.0.1:" + address.port + "/";
try {
    const browser = await chromium.launch(process.env.CHROME_PATH
        ? { executablePath: process.env.CHROME_PATH } : { channel: "chrome" });
    try {
        const page = await browser.newPage();
        await page.goto(url);
        const versions: Record<string, string> = {
            node: process.versions.node, v8: process.versions.v8, chrome: browser.version(),
        };
        const isolated = await page.evaluate(() => window.crossOriginIsolated);
        assert.ok(isolated, "Chrome benchmark must run in a cross-origin isolated page");
        const hostJS = new Function(jsSource)() as (n: number) => Timing;
        if (languages.includes("js")) await page.evaluate(source => { window.measureJS = new Function(source)(); }, jsSource);
        if (languages.includes("py")) {
            await page.addScriptTag({ url: url + "pyodide.js" });
            Object.assign(versions, await page.evaluate(async ({ indexURL, source }) => {
                window.python = await window.loadPyodide({ indexURL });
                window.python.runPython(source);
                return { pyodide: window.python.version, chromePython: window.python.runPython("sys.version") };
            }, { indexURL: url, source: pySource }));
        }
        const hostPy = languages.includes("py") ? await startPython() : undefined;
        try {
            if (hostPy) versions.cpython = await hostPy.receive();
            const samples: Sample[] = [];
            const start = new Date();
            for (const suite of inputs) {
                const { n, expected } = fixtures.get(suite)!;
                for (const lang of languages) {
                    const names: string[] = lang === "js" ? ["node", "chrome"] : ["cpython", "pyodide"];
                    for (let round = -1; round < rounds; ++round) {
                        // 初回を分け、反復ごとに対の先頭を入れ替える。
                        for (const name of round % 2 === 0 ? names : [...names].reverse()) {
                            const timing: Timing = name === "node" ? hostJS(n)
                                : name === "chrome" ? await page.evaluate(n => window.measureJS(n), n)
                                : name === "cpython" ? await hostPy!.measure(n)
                                : await page.evaluate(n => JSON.parse(window.python.runPython("measure(" + n + ")")), n);
                            assert.equal(timing.result, expected, suite + "/" + name);
                            assert.ok(Number.isFinite(timing.ms) && timing.ms >= 0);
                            samples.push({ suite, name, round, ...timing });
                            console.log(suite, name, round, timing.ms.toFixed(4), timing.result);
                        }
                        writeFileSync(destination, JSON.stringify({
                            start, end: new Date(), platform: process.platform, arch: process.arch, versions, isolated,
                            unit: "ms", inputs, languages, array: values.array, rounds, firstRound: -1, samples,
                        }, null, 2) + "\n");
                    }
                }
            }
        } finally {
            await hostPy?.close();
        }
    } finally {
        await browser.close();
    }
} finally {
    server.close();
}

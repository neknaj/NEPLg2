import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { launchChrome, loadWasm, median, runWasm, startNative } from "./native-pair.mts";

const root = fileURLToPath(new URL("../", import.meta.url));
const clang = process.env.CLANG || "clang";
const dir = resolve(process.argv[2] ?? join(root, "tmp/benchmarks/native-web"));
const phase = process.argv[3] ?? "all";
assert.ok(["all", "build", "run"].includes(phase));
const inputs = [
    { id: "fib", suite: "recursive-fibonacci", n: 35, expected: 9227465, count: 1 },
    { id: "f7", suite: "fannkuch-redux", n: 7, expected: 29200, count: 256 },
    { id: "f10", suite: "fannkuch-redux", n: 10, expected: 73196 * 128 + 38, count: 1 },
];
const rounds = 8;
const routes = ["native", "wasm", "direct"] as const;
type Route = typeof routes[number];
type Task = { lang: string, id: string, route: Route, count: number, expected: number };
type Sample = Task & { round: number, ms: number, result: number };
mkdirSync(dir, { recursive: true });

function build() {
    for (const { suite, n, id } of inputs) {
        const out = join(dir, id);
        execFileSync(process.execPath, [join(root, "benchmarks/run.mts"), suite, String(n), out], {
            env: { ...process.env, NEPL_BENCH_BUILD_ONLY: "1" }, stdio: "inherit", windowsHide: true,
        });
        for (const lang of ["nepl", "c"]) {
            // 両方の LLVM 経路に同じ IR を渡す。対象は外部呼び出しのない整数計算に限る。
            const flags = lang === "nepl" ? ["-DNEPL_ENTRY", join(out, "nepl.ll")] :
                ["-DNEPL_BENCH_EXPORT", join(out, "main.c")];
            execFileSync(clang, ["--target=x86_64-pc-windows-msvc", "-O3", ...flags,
                join(root, "benchmarks/native-runner.c"), "-o", join(out, lang + ".exe")],
                { stdio: "inherit", windowsHide: true });
        }
    }
}
if (phase !== "run") build();
if (phase === "build") process.exit(0);

const browser = await launchChrome();
const begin = new Date();
const results: Sample[] = [];
try {
    const page = await browser.newPage();
    for (const { id, expected, count } of inputs) {
        for (const lang of ["c", "nepl"]) {
            const modes = lang === "nepl" ? [...routes] : routes.slice(0, 2);
            const out = join(dir, id);
            const native = await startNative(join(out, lang + ".exe"));
            try {
                for (const route of modes.slice(1)) {
                    const file = join(out, (lang === "c" ? "c" : route === "direct" ? "nepl" : "nepl-opt") + ".wasm");
                    await loadWasm(page, file, route);
                }
                // 初回と予備実行 2 回を分け、反復時は順序を往復させる。
                for (let round = -3; round < rounds; ++round) {
                    const loops = round === -3 ? 1 : count;
                    for (const route of round % 2 ? [...modes].reverse() : modes) {
                        const { result, ms } = route === "native" ? await native.run(loops) : await runWasm(page, route, loops);
                        assert.equal(result, (expected * loops) >>> 0);
                        assert.ok(Number.isFinite(ms) && ms >= 0 && (round < 0 || ms > 0));
                        results.push({ id, lang, route, round, expected, count: loops, ms, result });
                    }
                }
                const medians = modes.map(route => median(results.filter(s =>
                    s.lang === lang && s.id === id && s.route === route && s.round >= 0).map(s => s.ms / s.count)));
                console.log(id, lang, ...medians.map(t => t.toFixed(5)));
            } finally {
                await native.end();
            }
        }
    }
    const versions = { chrome: browser.version(), node: process.versions.node,
        clang: execFileSync(clang, ["--version"], { encoding: "utf8", windowsHide: true }).split(/\r?\n/)[0] };
    writeFileSync(join(dir, "run.json"), JSON.stringify({ begin, end: new Date(), versions, rounds, results }, null, 2) + "\n");
} finally {
    await browser.close();
}

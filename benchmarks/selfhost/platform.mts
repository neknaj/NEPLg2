#!/usr/bin/env node
// 同じコンパイラ本体を起動し、組み込みの入力群を繰り返しコンパイルする。
import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { launchChrome, loadWasm, median, runWasm, startNative } from "../native-pair.mts";
import { build, load } from "./platform-build.mts";

const [directory, phase = "all", supplied] = process.argv.slice(2);
assert.ok(directory, "node benchmarks/selfhost/platform.mts <出力先> [all|prepare|build|run] [neplc.wasm]");
assert.ok(["all", "prepare", "build", "run"].includes(phase));
assert.ok(phase !== "run" || !supplied, "run では build 済みの測定対象を使用する。");
const dir = resolve(directory);
if (phase !== "run") build(dir, supplied, phase === "prepare");
if (phase === "prepare" || phase === "build") process.exit(0);

const metadata = load(dir);
const count: number = metadata.cases.length;
const rounds = Number(process.env.NEPL_BENCH_ROUNDS ?? 8);
assert.ok(Number.isSafeInteger(rounds) && rounds > 0);
const routes = ["native", "chrome"] as const;
type Route = typeof routes[number];
type Sample = { round: number; route: Route; result: number; ms: number };
const results: Sample[] = [];
const begin = new Date();
const browser = await launchChrome();
try {
    const page = await browser.newPage();
    const native = await startNative(join(dir, "compiler.exe"));
    try {
        await loadWasm(page, join(dir, "compiler.wasm"), "compiler");
        // 最初の一巡、予備実行 2 回、以後の反復を区別する。通信とモジュール初期化は計時区間の外に置く。
        for (let round = -3; round < rounds; ++round) {
            for (const route of round % 2 ? routes.toReversed() : routes) {
                const sample = route === "native" ? await native.run(1) : await runWasm(page, "compiler", 1);
                assert.equal(sample.result, count, `${route} の試行 ${round} で生成物の一致件数が異なる。`);
                assert.ok(Number.isFinite(sample.ms) && sample.ms > 0);
                results.push({ round, route, ...sample });
            }
        }
    } finally {
        await native.end();
    }
    const summary = routes.map(route => {
        const samples = results.filter(r => r.route === route);
        const ms = samples.filter(r => r.round >= 0).map(r => r.ms);
        return { route, first_ms: samples[0].ms, min_ms: Math.min(...ms), median_ms: median(ms), max_ms: Math.max(...ms) };
    });
    const report = {
        begin, end: new Date(), chrome: browser.version(), node: process.version, platform: process.platform,
        arch: process.arch, rounds, count, build: metadata, results, summary,
    };
    writeFileSync(join(dir, "run.json"), JSON.stringify(report, null, 2) + "\n");
    console.log(JSON.stringify({ count, rounds, summary }, null, 2));
} finally {
    await browser.close();
}

// 版ごとに空のキャッシュで開始し、同一のソースと標準ライブラリを別プロセスで検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { spawnSync }: typeof import("node:child_process") = require("node:child_process");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");

function run(exe: string, input: string, target: string, stdlib: string, dir: string) {
    const env: NodeJS.ProcessEnv = {
        ...process.env,
        NEPL_CHECK_CACHE_DIR: dir,
        NEPL_DISABLE_PROOF_CACHE: "1",
        NEPL_CLI_STAGE_TIMING: "1",
    };
    for (const key of ["NEPL_DISABLE_CHECK_CACHE", "NEPL_BOOTSTRAP_PROOF_CACHE",
        "NEPL_COMPILE_STAGE_TIMING", "NEPL_RESOURCE_PER_FUNCTION_TIMING", "NEPL_RESOURCE_OP_TIMING"]) {
        delete env[key];
    }
    const args = ["--check", "-i", input, "--stdlib-root", stdlib];
    if (target !== "auto") args.push("--target", target);
    const start = process.hrtime.bigint();
    const result = spawnSync(exe, args, { env, encoding: "utf8", windowsHide: true });
    const elapsedUs = Number(process.hrtime.bigint() - start) / 1000;
    if (result.error) throw result.error;
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout.trim(), "Check successful");
    const stages: Record<string, number> = {};
    for (const [, stage, us] of result.stderr.matchAll(/\[cli-stage\] (\w+)=(\d+)us/g)) {
        stages[stage] = Number(us);
    }
    assert("execute_inner" in stages, "NEPL_CLI_STAGE_TIMING is required");
    const files = fs.existsSync(dir) ? fs.readdirSync(dir).filter(p => p.endsWith(".neplcheck")) : [];
    assert(files.length <= 1);
    const bytes = files.length ? fs.statSync(path.join(dir, files[0])).size : 0;
    const hit = "exact_check_preload_hit_probe" in stages && !("loader_load" in stages);
    if (hit) assert(bytes > 0);
    return { elapsedUs, stagesUs: stages, bytes, hit };
}

function median(values: number[]) {
    const data = values.sort((a, b) => a - b);
    return (data[Math.floor(data.length / 2)] + data[Math.floor((data.length - 1) / 2)]) / 2;
}

// 順方向、逆方向とも全ての版が各順番を同じ回数ずつ占める。
function order(n: number, index: number) {
    const direction = index % 2 === 0 ? 1 : -1;
    return Array.from({ length: n }, (_, i) => (Math.floor(index / 2) + direction * i + n) % n);
}

function measure() {
    const [input, target, stdlib, directory, count, ...compilers] = process.argv.slice(2);
    const repeats = Number(count);
    assert(compilers.length > 0 && Number.isSafeInteger(repeats) && repeats > 0
        && repeats % (compilers.length * 2) === 0,
    "usage: node nodesrc/measure_check_cache.cts INPUT TARGET STDLIB NEW_DIRECTORY REPEATS CLI... (REPEATS must be a multiple of twice the compiler count)");
    const started = new Date().toISOString();
    fs.mkdirSync(directory);
    const versions = compilers.map((file, i) => {
        const exe = path.resolve(file);
        const dir = path.resolve(directory, String(i));
        const cold = run(exe, input, target, stdlib, dir);
        assert.equal(cold.hit, false);
        return { exe, dir, cold, runs: [] as ReturnType<typeof run>[] };
    });
    for (let r = 0; r < repeats; r++) {
        for (const index of order(versions.length, r)) {
            const v = versions[index];
            v.runs.push(run(v.exe, input, target, stdlib, v.dir));
        }
    }
    const finished = new Date().toISOString();
    const summary = versions.map(({ exe, cold, runs }) => ({
        exe, bytes: cold.bytes, hits: runs.filter(r => r.hit).length,
        medianUs: median(runs.map(r => r.elapsedUs)),
        minUs: Math.min(...runs.map(r => r.elapsedUs)), maxUs: Math.max(...runs.map(r => r.elapsedUs)),
        preloadMedianUs: runs.every(r => "exact_check_preload_hit_probe" in r.stagesUs)
            ? median(runs.map(r => r.stagesUs.exact_check_preload_hit_probe)) : null,
    }));
    fs.writeFileSync(path.join(directory,"results.json"), JSON.stringify({
        started, finished, input: path.resolve(input), target, stdlib: path.resolve(stdlib),
        platform: process.platform, arch: process.arch, node: process.version, repeats, summary, versions,
    }, null, 2) + "\n");
    console.log(JSON.stringify({ input, started, finished, repeats, summary }));
}

measure();

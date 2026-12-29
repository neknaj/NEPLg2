#!/usr/bin/env node
"use strict";

const assert = require("assert");
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");
const { spawnSync } = require("child_process");
const { collectTestCases } = require("./tests.js");

const repoRoot = path.resolve(__dirname, "..");
const testsJsPath = path.join(repoRoot, "nodesrc", "tests.js");
const testsJs = fs.readFileSync(testsJsPath, "utf8").replace(/\r\n/g, "\n");

function hashShardKey(s) {
    return crypto.createHash("sha256").update(String(s), "utf8").digest().readUInt32BE(0);
}

assert.match(testsJs, /\[--shard INDEX\/TOTAL\]/, "tests.js help must document shard syntax");

const tmpDir = path.join(repoRoot, "tmp", `tests-js-shard-policy-${process.pid}`);
fs.mkdirSync(tmpDir, { recursive: true });
const fixturePath = path.join(tmpDir, "one_case.n.md");
fs.writeFileSync(fixturePath, [
    "# one case",
    "",
    "neplg2:test",
    "```neplg2",
    "#entry main",
    "#indent 4",
    "fn main %fn void i32 \\void:",
    "    0",
    "```",
    "",
].join("\n"));

const relFixture = path.relative(repoRoot, fixturePath);
const fixtureId = `${relFixture}::doctest#1`;
const remainder = hashShardKey(`${relFixture}::1::${fixtureId}`) % 2;
const emptyShardIndex = remainder === 0 ? 2 : 1;
const outPath = path.join(tmpDir, "empty-shard.json");
const emptyShard = spawnSync(process.execPath, [
    testsJsPath,
    "-i",
    fixturePath,
    "--no-tree",
    "-o",
    outPath,
    "--shard",
    `${emptyShardIndex}/2`,
    "-j",
    "1",
], {
    cwd: repoRoot,
    encoding: "utf8",
});
assert.equal(emptyShard.status, 0, `empty shard must be a successful zero-result report\nstdout:\n${emptyShard.stdout}\nstderr:\n${emptyShard.stderr}`);
const emptyJson = JSON.parse(fs.readFileSync(outPath, "utf8"));
assert.deepEqual(emptyJson.summary, {
    total: 0,
    passed: 0,
    failed: 0,
    errored: 0,
    timed_out: 0,
    timeout_failed: 0,
    timeout_errored: 0,
    non_timeout_failed: 0,
    non_timeout_errored: 0,
});
assert.equal(emptyJson.scan.shard.cases_before, 1);
assert.equal(emptyJson.scan.shard.cases_after, 0);

// 入力の順序やディレクトリとの重複にかかわらず、同じ ID を一度だけ割り当てる。
const otherPath = path.join(tmpDir, "a_wasm_skip.n.md");
fs.writeFileSync(otherPath, fs.readFileSync(fixturePath, "utf8").replace("neplg2:test", "neplg2:test[skip_wasm]"));
const ordered = [otherPath, fixturePath];
const known = ordered.map(file => {
    const rel = path.relative(repoRoot, file);
    return hashShardKey(`${rel}::1::${rel}::doctest#1`) % 2 + 1;
});
for (const inputs of [[fixturePath, otherPath], [otherPath, fixturePath, tmpDir, otherPath]]) {
    assert.deepEqual(
        collectTestCases(inputs).map(c => c.id),
        ordered.map(file => `${path.relative(process.cwd(), file)}::doctest#1`),
    );
    for (const index of [1, 2]) {
        // LLVM の実行対象を含まない入力から、実行前の分割と Wasm の対象件数を検査する。
        const expected = known.filter(shard => shard === index).length;
        const reportPath = path.join(tmpDir, `partition-${inputs.length}-${index}.json`);
        const probe = spawnSync(process.execPath, [
            testsJsPath, ...inputs.flatMap(file => ["-i", file]),
            "--no-tree", "--no-stdlib", "--runner", "llvm", "--shard", `${index}/2`, "-o", reportPath,
        ], { cwd: repoRoot, encoding: "utf8" });
        assert.equal(probe.status, expected ? 1 : 0, probe.stderr);
        const report = JSON.parse(fs.readFileSync(reportPath, "utf8"));
        assert.deepEqual(report.scan.shard, {
            spec: `${index}/2`, index, total: 2, cases_before: 2, cases_after: expected,
        });
        if (expected) {
            assert.equal(report.results[0].id, "nodesrc/tests/no-runnable-doctests");
            assert.equal(report.results[0].detail.llvm_cases, 0);
            assert.equal(report.results[0].detail.wasm_cases, Number(known[1] === index));
        } else {
            assert.deepEqual(report.results, []);
        }
    }
}

const invalidShard = spawnSync(process.execPath, [
    testsJsPath,
    "-i",
    fixturePath,
    "--no-tree",
    "-o",
    path.join(tmpDir, "invalid-shard.json"),
    "--shard",
    "0/2",
    "-j",
    "1",
], {
    cwd: repoRoot,
    encoding: "utf8",
});
assert.notEqual(invalidShard.status, 0, "invalid shard index must be rejected");
assert.match(`${invalidShard.stdout}\n${invalidShard.stderr}`, /--shard index must be in 1\.\.TOTAL/);

console.log("nodesrc tests.js shard policy regression passed");

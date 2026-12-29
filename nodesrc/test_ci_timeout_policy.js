#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { spawnSync } = require("node:child_process");

const repoRoot = path.resolve(__dirname, "..");
const tmpDir = path.join(repoRoot, "tmp", `ci-timeout-policy-${process.pid}`);
const workflow = fs.readFileSync(path.join(repoRoot, ".github", "workflows", "ci.yml"), "utf8").replace(/\r\n/g, "\n");
const wrapper = path.join(repoRoot, "nodesrc", "ci_timeout.js");
fs.mkdirSync(tmpDir, { recursive: true });

function jobBlock(name) {
    const startMarker = `\n    ${name}:\n`;
    const start = workflow.indexOf(startMarker);
    assert(start >= 0, `ci workflow must define ${name} job`);
    const bodyStart = start + startMarker.length;
    const nextJob = workflow.slice(bodyStart).search(/\n    [A-Za-z0-9_-]+:\n/);
    const end = nextJob >= 0 ? bodyStart + nextJob : workflow.length;
    return workflow.slice(start, end);
}

function runWrapper(args, env = {}, script = wrapper) {
    return spawnSync(process.execPath, [script, ...args], {
        cwd: repoRoot,
        encoding: "utf8",
        env: {
            ...process.env,
            ...env,
        },
    });
}

function splitWrappedCommand(line) {
    const commandSeparator = " -- ";
    const separatorIndex = line.indexOf(commandSeparator);
    assert(separatorIndex >= 0, `ci_timeout.js command must use an explicit -- separator:\n${line}`);
    return {
        wrapperArgs: line.slice(0, separatorIndex),
        commandArgs: line.slice(separatorIndex + commandSeparator.length),
    };
}

assert.doesNotMatch(workflow, /timeout --signal=KILL/, "CI must not use raw GNU timeout because it cannot report timeout as nonfatal");

for (const jobName of [
    "compile-test",
    "rust-test",
    "nm-compile",
    "wasi-test",
    "nmd-doctest",
    "tutorials-test",
    "examples-test",
    "stdlib-test",
    "llvm-test",
]) {
    const job = jobBlock(jobName);
    assert.match(job, /timeout-minutes:\s+15/, `${jobName} must give the 10 minute wrapper room to report a timeout`);
}

for (const line of workflow.split("\n").filter((l) => l.includes("node nodesrc/tests.js"))) {
    const wrapped = splitWrappedCommand(line);
    assert.match(wrapped.wrapperArgs, /node nodesrc\/ci_timeout\.js --minutes \d+/, "doctest runner must be guarded by ci_timeout.js");
    assert.match(wrapped.wrapperArgs, /--timeout-nonfatal/, "doctest wrapper must report command timeout as nonfatal in CI");
    assert.match(wrapped.commandArgs, /node nodesrc\/tests\.js/, "doctest wrapper must execute nodesrc/tests.js");
    assert.match(wrapped.commandArgs, /--timeout-nonfatal/, "doctest runner must keep structured timeout-only errors nonfatal in CI");
}

for (const line of workflow.split("\n").filter((l) => l.includes("node nodesrc/ci_timeout.js") && !l.includes("node nodesrc/tests.js"))) {
    const wrapped = splitWrappedCommand(line);
    const runsSelfhostStructuredReporter = wrapped.commandArgs.includes("node nodesrc/run_selfhost_doctest_check.js");
    const runsRustTests = wrapped.commandArgs.includes("cargo test --all --all-features --no-fail-fast");
    if (runsSelfhostStructuredReporter) {
        assert.match(
            wrapped.wrapperArgs,
            /--timeout-marker\s+"\$\{timeout_marker\}"/,
            "selfhost timeout-nonfatal wrappers must emit an explicit timeout marker",
        );
        assert.match(
            wrapped.wrapperArgs,
            /--timeout-nonfatal/,
            "selfhost compiler-check timeout should be nonfatal only with a structured timeout artifact",
        );
        assert.match(
            workflow,
            /node nodesrc\/complete_selfhost_doctest_artifact\.js --marker "\$\{timeout_marker\}" --json "\$\{\{ matrix\.output \}\}"/,
            "selfhost timeout marker must be converted into the published doctest JSON artifact",
        );
    } else if (runsRustTests) {
        assert.match(
            wrapped.wrapperArgs,
            /--timeout-nonfatal/,
            "Rust test timeouts must be detected without failing CI because this suite can exceed the wrapper budget",
        );
        assert.match(
            wrapped.commandArgs,
            /cargo test --all --all-features --no-fail-fast/,
            "Rust test timeout policy must still run the full cargo test suite",
        );
    } else {
        assert.doesNotMatch(
            wrapped.wrapperArgs,
            /--timeout-nonfatal/,
            "non-doctest CI timeout wrappers must remain fatal unless the step can publish structured timeout-only results",
        );
    }
}

const nonTimeoutFailure = runWrapper([
    "--timeout-ms",
    "10000",
    "--label",
    "non-timeout failure",
    "--",
    process.execPath,
    "-e",
    "process.exit(7)",
]);
assert.equal(nonTimeoutFailure.status, 7, "ci_timeout.js must preserve non-timeout command failures");

const timeoutSuccess = runWrapper([
    "--timeout-ms",
    "1",
    "--label",
    "timeout strict",
    "--",
    process.execPath,
    "-e",
    "setTimeout(() => {}, 10000)",
]);
assert.equal(timeoutSuccess.status, 124, "ci_timeout.js must fail on command timeouts by default");
assert.match(
    `${timeoutSuccess.stdout}\n${timeoutSuccess.stderr}`,
    /timeout strict timed out/,
    "ci_timeout.js must report detected command timeouts",
);

const timeoutNonfatal = runWrapper([
    "--timeout-ms",
    "1",
    "--label",
    "timeout nonfatal",
    "--timeout-marker",
    path.join(tmpDir, "timeout-success.json"),
    "--timeout-nonfatal",
    "--",
    process.execPath,
    "-e",
    "setTimeout(() => {}, 10000)",
]);
assert.equal(timeoutNonfatal.status, 0, "ci_timeout.js must make detected command timeouts nonfatal only when explicitly requested");
assert.match(
    `${timeoutNonfatal.stdout}\n${timeoutNonfatal.stderr}`,
    /timeout nonfatal timed out/,
    "ci_timeout.js must report detected command timeouts",
);
const timeoutMarker = JSON.parse(fs.readFileSync(path.join(tmpDir, "timeout-success.json"), "utf8"));
assert.equal(timeoutMarker.timed_out, true, "ci_timeout.js must write an explicit timeout marker when requested");
assert.equal(timeoutMarker.label, "timeout nonfatal");

// コマンドの時間切れと各テストの時間切れを独立に扱う。
const { doctestCommand, summarize } = require("./doctest_progress");
const { reportStamp, timedOutDoctestVerdict } = require("./ci_timeout");
const reportPath = path.join(tmpDir, "result.json");
const command = { output: reportPath, timeoutNonfatal: true };
const passed = { id: "ok", status: "pass" };
const timeout = { id: "limit", status: "error", phase: "compile", timeout: { after_ms: 20 } };
const failed = { id: "wrong", status: "fail", phase: "run" };
const errored = { id: "error", status: "error", error: "timeout in an assertion" };

function report(results, changes = {}) {
    fs.writeFileSync(reportPath, JSON.stringify({
        schema: "neplg2-doctest/v1", partial: true, results, summary: summarize(results), ...changes,
    }));
}

assert.equal(doctestCommand({
    command: process.execPath,
    args: [path.join(repoRoot, "nodesrc", "run_selfhost_doctest_check.js"), "-o", reportPath, "--failure-nonfatal"],
}), null, "selfhost investigations have a separate failure policy");
report([passed]);
assert.equal(timedOutDoctestVerdict(command).code, 0);
assert.throws(() => timedOutDoctestVerdict(command, reportStamp(reportPath)), /missing current/);
assert.throws(() => timedOutDoctestVerdict({ output: path.join(tmpDir, "absent.json") }), /missing current/);
report([timeout]);
assert.equal(timedOutDoctestVerdict(command).code, 0);
assert.equal(timedOutDoctestVerdict({ output: reportPath, timeoutNonfatal: false }).code, 1);
report([failed, timeout], { partial: false });
assert.equal(timedOutDoctestVerdict(command).code, 1);
report([errored]);
assert.equal(timedOutDoctestVerdict(command).code, 1, "a message containing timeout is not a structured timeout");
report([{ ...failed, timeout: [] }]);
assert.throws(() => timedOutDoctestVerdict(command), /invalid doctest report/);
report([failed], { summary: summarize([passed]) });
assert.throws(() => timedOutDoctestVerdict(command), /inconsistent doctest summary/);
fs.writeFileSync(reportPath, "{");
assert.throws(() => timedOutDoctestVerdict(command), SyntaxError);

// 実際に子プロセスを停止させ、監視用 JSON より新しい追記も終了判定に使う。
const localWrapper = path.join(tmpDir, "ci_timeout.js");
fs.copyFileSync(wrapper, localWrapper);
fs.copyFileSync(path.join(__dirname, "doctest_progress.js"), path.join(tmpDir, "doctest_progress.js"));
const localRunner = path.join(tmpDir, "tests.js");
fs.writeFileSync(localRunner, `
    const fs = require("node:fs");
    const { createPartialOutput } = require("./doctest_progress");
    const rows = [];
    const output = process.argv[3];
    const { writePartialOutput } = createPartialOutput(output, { schema: "neplg2-doctest/v1" }, rows, 3);
    writePartialOutput("started");
    rows.push(${JSON.stringify(timeout)});
    writePartialOutput("progress");
    if (process.env.MIXED === "1") {
        const previous = fs.readFileSync(output);
        rows.push({ ...${JSON.stringify(failed)}, timing: { compiler_session_cache_before: { files: 1 } } });
        writePartialOutput("progress");
        fs.writeFileSync(output, previous);
    }
    setTimeout(() => process.exit(17), 10000);
`);
for (const mixed of [false, true]) {
    const run = runWrapper([
        "--timeout-ms", "1500", "--timeout-nonfatal", "--",
        process.execPath, localRunner, "-o", reportPath, "--timeout-nonfatal",
    ], { GITHUB_ACTIONS: "true", NEPL_TEST_PROGRESS_FLUSH_EVERY: "1", MIXED: mixed ? "1" : "0" }, localWrapper);
    assert.equal(run.status, mixed ? 1 : 0, run.stderr);
    assert.match(run.stdout, /timed out/);
    const recovered = JSON.parse(fs.readFileSync(reportPath, "utf8"));
    assert.equal(recovered.summary.non_timeout_failed, Number(mixed));
    assert.equal(recovered.summary.timeout_errored, 1);
    if (mixed) assert.equal(recovered.results[1].timing.compiler_session_cache_before.files, 1);
}

console.log("CI timeout policy regression passed");

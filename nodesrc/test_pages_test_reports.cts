const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const fs: typeof import("node:fs") = require("node:fs");
const os: typeof import("node:os") = require("node:os");
const path: typeof import("node:path") = require("node:path");
const { compactReport, compactDirectory, previousReports } = require("./pages_test_reports.cts");

const report = {
    partial: true,
    summary: { total: 3, passed: 1, failed: 1, timed_out: 1 },
    results: [
        { id: "ok", stdout: "あ\n", timing: { compile_ms: 1, compiler_session_stats: { hits: 2 } } },
        { id: "err", error: "error[type.return.mismatch]", timing: null },
        { id: "timeout", timeout: true, timing: { compiler_session_cache_hits: 5 } },
    ],
};
const verbose = structuredClone(report);
Object.assign(verbose.results[0].timing!, {
    compiler_session_cache_before: { keys: ["A"] },
    compiler_session_cache_after: { keys: ["A", "B"] },
    compiler_session_prewarm_cache_before: {},
    compiler_session_prewarm_cache_after: {},
});

test("only the four cache snapshots are omitted, including on partial runs", () => {
    const compact = compactReport(JSON.stringify(verbose));
    assert.deepEqual(JSON.parse(compact), report);
    assert.equal(compactReport(compact), compact);
    assert.throws(() => compactReport("{}"), /results/);
    assert.throws(() => compactReport("{"));
});

test("compaction leaves the status and the original artifact intact", t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "nepl-report-"));
    t.after(() => fs.rmSync(root, { recursive: true }));
    const dest = path.join(root, "tests");
    fs.mkdirSync(dest);
    const source = path.join(root, "tests-current.json");
    const target = path.join(dest, "tests-current.json");
    const status = path.join(dest, "status.json");
    fs.writeFileSync(source, JSON.stringify(verbose));
    fs.copyFileSync(source, target);
    fs.writeFileSync(status, "{}");
    compactDirectory(dest);
    assert.deepEqual(JSON.parse(fs.readFileSync(source, "utf8")), verbose);
    assert.deepEqual(JSON.parse(fs.readFileSync(target, "utf8")), report);
    assert.equal(fs.readFileSync(status, "utf8"), "{}");
});

for (const pending of [false, true]) {
    test("keeps the completed revision with its own reports, pending=" + pending, async t => {
        const root = fs.mkdtempSync(path.join(os.tmpdir(), "nepl-previous-"));
        t.after(() => fs.rmSync(root, { recursive: true }));
        const base = new URL("https://example.org/project/");
        const prefix = "/project/tests/" + (pending ? "last-completed/" : "");
        const final = { state: "final", head_sha: "completed" };
        const requests: string[] = [];
        await previousReports(base, root, ["tests-current.json"], async (url: URL) => {
            requests.push(url.pathname);
            if (url.pathname === prefix + "status.json") return JSON.stringify(final);
            if (url.pathname === prefix + "tests-current.json") return JSON.stringify(verbose);
            return JSON.stringify({ state: "pending", head_sha: "new" });
        });
        const expected = [prefix + "status.json", prefix + "tests-current.json"];
        if (pending) expected.unshift("/project/tests/status.json");
        assert.deepEqual(requests, expected);
        assert.deepEqual(JSON.parse(fs.readFileSync(path.join(root, "status.json"), "utf8")), final);
        assert.deepEqual(JSON.parse(fs.readFileSync(path.join(root, "tests-current.json"), "utf8")), report);
    });
}

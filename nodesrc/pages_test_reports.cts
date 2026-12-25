// Actions の成果物には詳細な計測記録を残し、Pages に複製する集計だけを縮小する。
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");

const snapshots = [
    "compiler_session_cache_before",
    "compiler_session_cache_after",
    "compiler_session_prewarm_cache_before",
    "compiler_session_prewarm_cache_after",
] as const;

type Report = {
    results: Array<{ timing?: Record<string, unknown> | null }>;
};

function compactReport(text: string): string {
    const report: Report = JSON.parse(text);
    if (!Array.isArray(report.results)) throw new Error("Expected a test report with a results array");
    for (const result of report.results) {
        if (!result.timing) continue;
        for (const key of snapshots) delete result.timing[key];
    }
    return JSON.stringify(report) + "\n";
}

function compactDirectory(root: string) {
    for (const file of fs.readdirSync(root)) {
        if (!file.endsWith(".json") || file === "status.json") continue;
        const target = path.join(root, file);
        const before = fs.statSync(target).size;
        const output = compactReport(fs.readFileSync(target, "utf8"));
        fs.writeFileSync(target, output);
        console.log(file, before, "->", Buffer.byteLength(output), "bytes");
    }
}

async function download(url: URL) {
    const response = await fetch(url, { signal: AbortSignal.timeout(20_000) });
    if (!response.ok) throw new Error("HTTP " + response.status + " for " + url);
    return response.text();
}

// 先行公開が連続した場合も、最後に集計が完了した版の結果と状態を対にして引き継ぐ。
async function previousReports(base: URL, directory: string, files: string[], read = download) {
    let prefix = new URL("tests/", base);
    let status = JSON.parse(await read(new URL("status.json", prefix)));
    if (status.state === "pending") {
        prefix = new URL("last-completed/", prefix);
        status = JSON.parse(await read(new URL("status.json", prefix)));
    }
    if (status.state !== "final") return;
    fs.mkdirSync(directory, { recursive: true });
    for (const file of files) {
        if (!/^[a-z0-9-]+\.json$/.test(file) || file === "status.json") throw new Error("Invalid report name");
        try {
            const content = await read(new URL(file, prefix));
            fs.writeFileSync(path.join(directory, file), compactReport(content));
        } catch (error) {
            console.warn("Previous test result unavailable", file, error);
        }
    }
    fs.writeFileSync(path.join(directory, "status.json"), JSON.stringify(status) + "\n");
}

module.exports = { compactReport, compactDirectory, previousReports };

if (require.main === module) {
    const [mode, target, base, ...names] = process.argv.slice(2);
    if (mode === "compact" && target) {
        compactDirectory(target);
    } else if (mode === "previous" && target && base) {
        previousReports(new URL(base), target, names).catch(error => {
            console.warn("No completed report set available", error);
        });
    } else {
        throw new Error("Expected compact DIRECTORY or previous DIRECTORY SITE_URL FILE...");
    }
}

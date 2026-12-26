// 進捗の判定は文書の各行に記録し、検証済みの件数と従来の Issue の集計を分ける。
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { parseArgs }: typeof import("node:util") = require("node:util");
const { buildIndex, checkIssues } = require("./issues.js");
const { progressHistory } = require("./implementation_history.cts");
const root = path.resolve(__dirname, "..");
const documentPath = path.join(root, "doc/neplg2/implementation_progress.md");
const start = "<!-- progress:start -->";
const end = "<!-- progress:end -->";
const states = ["検証済み", "一部対応", "未着手", "未判定"] as const;
type State = typeof states[number];
type Item = { id: string; area: string; state: State; goal: string; evidence: string };
type Issue = { id: string; title: string; priority: string; resolved: boolean; status: string; area: string; updated: string };

function parseDocument(source: string) {
    const date = source.match(/^基準日 (\d{4}-\d{2}-\d{2})$/m)?.[1];
    if (!date || !Number.isFinite(Date.parse(date)) || new Date(date).toISOString().slice(0, 10) !== date) {
        throw Error("基準日を YYYY-MM-DD で指定する必要がある。");
    }
    const [before, section, after, ...rest] = source.split(/^## (?:判定の根拠|更新方法)$/m);
    if (!section || !after || rest.length || before.split(start).length !== 2 ||
        before.split(end).length !== 2 || before.indexOf(start) >= before.indexOf(end)) {
        throw Error("集計範囲または判定表が欠落している。");
    }
    const items: Item[] = [];
    const ids = new Set<string>();
    const areas = new Map<string, string>();
    let area = "";
    for (const line of section.split("\n")) {
        if (!line.trim() || line === "| ID | 状態 | 完了条件 | 根拠・残る確認事項 |" || line === "|---|---|---|---|") continue;
        const heading = line.match(/^### ([A-Z])　(.+)$/);
        if (heading) {
            if (areas.has(heading[1])) throw Error("分野が重複している。 " + line);
            area = heading[1] + "　" + heading[2];
            areas.set(heading[1], area);
            continue;
        }
        const cells = line.split("|").map(cell => cell.trim());
        const [, id, state, goal, evidence] = cells;
        if (cells.length !== 6 || cells[0] || cells[5] || !/^[A-Z]\d{2,}$/.test(id) ||
            !area || areas.get(id[0]) !== area || !states.includes(state as State) || !goal || !evidence) {
            throw Error("判定表の形式、状態、完了条件、根拠を確認する必要がある。 " + line);
        }
        if (ids.has(id)) throw Error("ID が重複している。 " + id);
        ids.add(id);
        items.push({ id, area, state: state as State, goal, evidence });
    }
    if (!items.length || [...areas.values()].some(area => !items.some(x => x.area === area))) {
        throw Error("判定項目のない分野がある。");
    }
    return { date, items };
}

function countItems(items: Item[]) {
    const counts = { 検証済み: 0, 一部対応: 0, 未着手: 0, 未判定: 0 };
    for (const { state } of items) counts[state]++;
    const total = items.length;
    return { ...counts, total, remaining: total - counts.検証済み, percent: (counts.検証済み * 100 / total).toFixed(1) };
}

function issueStats(issues: Issue[]) {
    if (!issues.length) throw Error("Issue 台帳が空である。");
    const byStatus: Record<string, number> = { verified: 0, fixed: 0, wontfix: 0, open: 0, investigating: 0 };
    const byPriority: Record<string, number> = { P0: 0, P1: 0, P2: 0, P3: 0 };
    for (const issue of issues) {
        const resolved = ["verified", "fixed", "wontfix"].includes(issue.status);
        if (resolved !== issue.resolved) throw Error("status と resolved が矛盾している。 " + issue.id);
        byStatus[issue.status]++;
        if (!resolved) byPriority[issue.priority]++;
    }
    return { total: issues.length, byStatus, byPriority,
        unresolved: issues.filter(x => !x.resolved).map(({ id, priority, title, area, updated }) =>
            ({ id, priority, title, area, updated })) };
}

function reportFor(source: string, issues: Issue[]) {
    const { date, items } = parseDocument(source);
    const areas = [...new Set(items.map(item => item.area))].map(area =>
        ({ area, ...countItems(items.filter(item => item.area === area)) }));
    return { date, states, total: countItems(items), areas, items, legacy: issueStats(issues) };
}

type Report = ReturnType<typeof reportFor>;

function summary(report: Report) {
    const { total: t, areas, legacy } = report;
    const { byStatus: s, byPriority: p } = legacy;
    const row = (name: string, counts: ReturnType<typeof countItems>) =>
        "| " + [name, counts.total, ...states.map(state => counts[state]), counts.percent + "%"].join(" | ") + " |";
    return [
        start,
        "**全 " + t.total + " 件のうち " + t.検証済み + " 件を検証済み（" + t.percent + "%）。残り " + t.remaining + " 件。**",
        "",
        "| 分野 | 対象 | 検証済み | 一部対応 | 未着手 | 未判定 | 検証済みの割合 |",
        "|---|---:|---:|---:|---:|---:|---:|",
        ...areas.map(c => row(c.area, c)),
        row("全体", t),
        "",
        "[従来の Issue 台帳](../../issues/index.md)は全 " + legacy.total + " 件。検証済み（verified）" + s.verified +
        " 件、修正済み（fixed）" + s.fixed + " 件、対応見送り（wontfix）" + s.wontfix +
        " 件、調査中 " + s.investigating + " 件、未対応 " + s.open + " 件である。未解決 " + legacy.unresolved.length +
        " 件の内訳は " + Object.entries(p).map(([k, n]) => k + " が " + n + " 件").join("、") +
        "。対象の重複と判定基準の違いがあるため、上の件数には加えない。",
        end,
    ].join("\n");
}

function refresh(source: string, report: Report) {
    return source.slice(0, source.indexOf(start)) + summary(report) + source.slice(source.indexOf(end) + end.length);
}

// 判定表の順序を維持し、更新記録のある行に限って表示順位を付与する。同時刻の行は台帳順に並ぶ。
function rankUpdates<T extends { updated?: string; pending?: boolean }>(rows: T[]) {
    const dated = rows.filter(x => x.pending || x.updated);
    dated.sort((a, b) => Number(!!b.pending) - Number(!!a.pending) ||
        (b.updated ?? "").localeCompare(a.updated ?? ""));
    const positions = new Map(dated.map((row, index) => [row, index]));
    return rows.map(row => ({ ...row, rank: positions.get(row) }));
}

// Markdown の比較表を進捗ページと共有する。本文と測定条件はリンク先で参照できる。
function performanceTables(markdown: string) {
    const blocks = markdown.replaceAll("\r\n", "\n").split(/^## /m).slice(1);
    const tables = [];
    for (const block of blocks) {
        const [title, ...lines] = block.split("\n");
        const start = lines.findIndex(line => line.startsWith("| "));
        if (start < 0) continue;
        const rows = [];
        for (const line of lines.slice(start)) {
            if (!line.startsWith("| ")) break;
            rows.push(line.slice(1, -1).split("|").map(s => s.trim()));
        }
        const [columns, rule, ...values] = rows;
        if (!values.length || !rule.every(v => /^:?-{3,}:?$/.test(v))
            || rows.some(row => row.length !== columns.length || row.some(cell => !cell))) {
            throw Error("性能比較表の列を確認する必要がある。 " + title);
        }
        tables.push({ title, columns, values, note: lines.slice(start + rows.length).find(line => line.trim()) });
    }
    return tables;
}

function renderHtml(template: string, report: Report, target?: string, history = progressHistory(report.items)) {
    const marker = "<!-- REPORT -->";
    if (template.split(marker).length !== 2) throw Error("HTML の挿入位置が不明である。");
    // 文書に HTML の終了タグや置換文字列が含まれる場合も、本文をデータとして扱う。
    const href = (file: string) => {
        const full = path.resolve(root, file);
        if (target && full.startsWith(root + path.sep) && fs.existsSync(full)) {
            return path.relative(path.dirname(target), full).split(path.sep).join("/");
        }
    };
    const items = rankUpdates(report.items.map(item => {
        const files: Record<string, string> = {};
        if (target) {
            for (const [, file] of item.evidence.matchAll(/\]\((\.\.?\/[\w./-]+)\)/g)) {
                const url = href(path.resolve(path.dirname(documentPath), file));
                if (url) files[file] = url;
            }
        }
        const record = history.records[item.id];
        const updated = record.entries.find((entry: { kind: string }) => entry.kind !== "登録")?.at;
        return { ...item, files, ...record, updated };
    }));
    const unresolved = rankUpdates(report.legacy.unresolved.map(item =>
        ({ ...item, href: href("issues/items/" + item.id + ".md") })));
    const legacy = { ...report.legacy, unresolved };
    const { generated, head, dirty } = history;
    const benchmarks = performanceTables(fs.readFileSync(path.join(root, "doc/neplg2/performance_comparison.md"), "utf8"));
    return template.replace(marker, () =>
        JSON.stringify({ ...report, items, legacy, generated, head, dirty, benchmarks }).replaceAll("<", "\\u003c"));
}

function main() {
    const { values } = parseArgs({ options: {
        serve: { type: "boolean" },
        write: { type: "boolean" }, check: { type: "boolean" }, json: { type: "boolean" }, html: { type: "string" },
    } });
    if (Object.keys(values).length > 1) throw Error("出力方法を一つ指定する。");
    const raw = fs.readFileSync(documentPath, "utf8");
    const source = raw.replaceAll("\r\n", "\n");
    const dir = path.join(root, "issues");
    const { errors } = checkIssues(dir);
    if (errors.length) throw Error(errors.join("\n"));
    const report = reportFor(source, buildIndex(dir).issues);
    const updated = refresh(source, report);
    if (values.write) {
        if (updated !== source) fs.writeFileSync(documentPath, raw.includes("\r\n") ? updated.replaceAll("\n", "\r\n") : updated);
    } else if (values.check) {
        if (updated !== source) throw Error("集計が古い。--write で更新する。");
        for (const [, link] of source.matchAll(/\]\((\.\.?\/[^)]+)\)/g)) {
            if (!fs.existsSync(path.resolve(path.dirname(documentPath), link))) throw Error("参照先がない。 " + link);
        }
    } else if (values.json) {
        console.log(JSON.stringify(report, null, 2));
        return;
    } else if (values.html !== undefined || values.serve) {
        const target = values.serve ? path.join(root, "tmp", "implementation_progress.html") : path.resolve(values.html!);
        if (!target.endsWith(".html") || target === path.join(__dirname, "implementation_progress.html")) {
            throw Error("出力先には別の .html ファイルを指定する。");
        }
        const template = fs.readFileSync(path.join(__dirname, "implementation_progress.html"), "utf8");
        fs.mkdirSync(path.dirname(target), { recursive: true });
        fs.writeFileSync(target, renderHtml(template, report, target));
        if (values.serve) {
            require("./implementation_progress_server.cts").serveProgress();
            return;
        }
    }
    console.log(summary(report));
}

module.exports = { reportFor, refresh, renderHtml, performanceTables };
if (require.main === module) {
    try {
        main();
    } catch (e) {
        console.error(e instanceof Error ? e.message : e);
        process.exitCode = 1;
    }
}

// 進捗の判定は文書の各行に記録し、検証済みの件数と従来の Issue の集計を分ける。
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { parseArgs }: typeof import("node:util") = require("node:util");
const { buildIndex, checkIssues } = require("./issues.js");
const { linkedDocuments } = require("./implementation_links.cts");
const { progressHistory, revisions, timestamp } = require("./implementation_history.cts");
const root = path.resolve(__dirname, "..");
const documentPath = path.join(root, "doc/neplg2/implementation_progress.md");
const start = "<!-- progress:start -->";
const end = "<!-- progress:end -->";
const states = ["検証済み", "一部対応", "未着手", "未判定"] as const;
type State = typeof states[number];
// 進捗表の初版 8c32a8ea6 に含まれる ID を固定し、履歴のない配布物でも同じ区分を用いる。
const initialIds = new Set([
    "A01 A02 A03 A04 A05",
    "B01 B02 B03 B04 B05 B06 B07 B08 B09",
    "C01 C02 C03 C04 C05 C06 C07 C08 C09 C10 C11 C12",
    "D01 D02 D03 D04 D05 D06",
    "E01 E02 E03 E04 E05 E06 E07 E08",
    "F01 F02 F03 F04 F05",
    "G01 G02 G03 G04 G05 G06",
    "H01 H02 H03 H04 H05",
].flatMap(line => line.split(" ")));
const plans = ["当初の計画", "追加項目"] as const;
const workKinds = ["修正", "新規実装"] as const;
type WorkKind = typeof workKinds[number];
type Item = { id: string; area: string; work: WorkKind; plan: typeof plans[number]; state: State; goal: string; evidence: string };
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
    let work: WorkKind = "修正";
    for (const line of section.split("\n")) {
        if (!line.trim() || line === "| ID | 状態 | 完了条件 | 根拠・残る確認事項 |" || line === "|---|---|---|---|") continue;
        const heading = line.match(/^### ([A-Z])　(.+)$/);
        if (heading) {
            if (areas.has(heading[1])) throw Error("分野が重複している。 " + line);
            area = heading[1] + "　" + heading[2];
            areas.set(heading[1], area);
            work = "修正";
            continue;
        }
        const kind = workKinds.find(name => line === "#### " + name);
        if (area && kind) {
            work = kind;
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
        const plan = initialIds.has(id) ? plans[0] : plans[1];
        items.push({ id, area, work, plan, state: state as State, goal, evidence });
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
    const byArea = (rows: Item[]) => [...new Set(rows.map(item => item.area))].map(area =>
        ({ area, ...countItems(rows.filter(item => item.area === area)) }));
    const groups = plans.flatMap(plan => {
        const rows = items.filter(item => item.plan === plan);
        return rows.length ? [{ plan, areas: byArea(rows), total: countItems(rows) }] : [];
    });
    const workGroups = workKinds.flatMap(work => {
        const rows = items.filter(item => item.work === work);
        return rows.length ? [{ work, areas: byArea(rows), total: countItems(rows) }] : [];
    });
    return { date, states, total: countItems(items), areas: byArea(items), groups, workGroups, items, legacy: issueStats(issues) };
}

type Report = ReturnType<typeof reportFor>;

function summary(report: Report) {
    const { total: t, groups, workGroups, legacy } = report;
    const { byStatus: s, byPriority: p } = legacy;
    const row = (name: string, counts: ReturnType<typeof countItems>) =>
        "| " + [name, counts.total, ...states.map(state => counts[state]), counts.percent + "%"].join(" | ") + " |";
    return [
        start,
        "**全 " + t.total + " 件のうち " + t.検証済み + " 件を検証済み（" + t.percent + "%）。残り " + t.remaining + " 件。**",
        "",
        ...[...workGroups.map(g => ({ title: g.work + "進捗", ...g })),
            ...groups.map(g => ({ title: g.plan, ...g }))].flatMap(({ title, areas, total }) => [
            "### " + title,
            "",
            "| 分野 | 対象 | 検証済み | 一部対応 | 未着手 | 未判定 | 検証済みの割合 |",
            "|---|---:|---:|---:|---:|---:|---:|",
            ...areas.map(c => row(c.area, c)),
            row("小計", total),
            "",
        ]),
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
type Comparison = { measured: string; versions: string };

function comparison(measured: string, versions: string, title: string): Comparison {
    const date = measured.match(/^(\d{4}-\d{2}-\d{2})(?: (?:[01]\d|2[0-3]):[0-5]\d(?:[〜、](?:[01]\d|2[0-3]):[0-5]\d)?)?$/)?.[1];
    if (!date || !Number.isFinite(Date.parse(date)) || new Date(date).toISOString().slice(0, 10) !== date ||
        !versions.trim() || !versions.includes("→")) {
        throw Error("測定日と比較対象を確認する必要がある。 " + title);
    }
    return { measured, versions };
}

function performanceTables(markdown: string, requireComparison = false) {
    const blocks = markdown.replaceAll("\r\n", "\n").split(/^## /m).slice(1);
    const tables = [];
    for (const block of blocks) {
        const [title, ...lines] = block.split("\n");
        const start = lines.findIndex(line => line.trimStart().startsWith("|"));
        if (start < 0) continue;
        const rows = [];
        for (const line of lines.slice(start)) {
            const row = line.trim();
            if (!row.startsWith("|")) break;
            const cells = row.endsWith("|") ? row.slice(1, -1) : row.slice(1);
            rows.push(cells.split("|").map(s => s.trim()));
        }
        const [columns, rule, ...values] = rows;
        if (!values.length || !rule.every(v => /^:?-{3,}:?$/.test(v))
            || rows.some(row => row.length !== columns.length || row.some(cell => !cell))) {
            throw Error("性能比較表の列を確認する必要がある。 " + title);
        }
        const note = lines.slice(start + rows.length).find(line => line.trim());
        const details = lines.slice(0, start);
        const field = (key: string) => details.filter(line => line.startsWith("**"+key+"**"))
            .map(line => line.slice(key.length + 4).trim());
        const meta = [field("分類"), field("目的"), field("有効な比較")];
        const hasMeta = meta.some(group => group.length);
        if (hasMeta && meta.some(group => group.length !== 1 || !group[0])) {
            throw Error("分類、目的、有効な比較をそれぞれ一つ記載する。 " + title);
        }
        const context = hasMeta ? { group: meta[0][0], purpose: meta[1][0], scope: meta[2][0] } : {};
        const dates = field("測定日");
        const versions = field("比較対象");
        if (columns.includes("測定日") || columns.includes("比較対象")) {
            if (columns.at(-2) !== "測定日" || columns.at(-1) !== "比較対象" || dates.length || versions.length) {
                throw Error("測定日と比較対象は表の末尾に一組で記載する。 " + title);
            }
            const perRow = values.map(row => comparison(row.at(-2)!, row.at(-1)!, title));
            tables.push({ title, ...context, columns: columns.slice(0, -2), values: values.map(row => row.slice(0, -2)), note, perRow });
        } else if (dates.length === 1 && versions.length === 1) {
            tables.push({ title, ...context, columns, values, note, common: comparison(dates[0], versions[0], title) });
        } else if (requireComparison || dates.length || versions.length) {
            throw Error("測定日と比較対象を表の前に一組で記載する。 " + title);
        } else {
            tables.push({ title, ...context, columns, values, note });
        }
    }
    return tables;
}

const comparisonDocument = "doc/neplg2/performance_comparison.md";
function readComparisons(source = fs.readFileSync(path.join(root, comparisonDocument), "utf8")) {
    const tables = performanceTables(source, true);
    for (const table of tables) {
        if (!table.purpose || !table.scope || !table.group) {
            throw Error("分類、目的、有効な比較が必要である。 " + table.title);
        }
    }
    return tables;
}

// 前回の出力があれば ID と内容で照合する。HTML の再生成や別の項目の更新で時刻を進めない。
type LocalItem = Item & { pending?: boolean; editedAt?: string; observed?: boolean };
type LocalSnapshot = { rows: Map<string, LocalItem>; saved: string };

function previousReport(html: string, saved: Date): LocalSnapshot {
    const data = html.match(/<script type="application\/json" id="data">([\s\S]*?)<\/script>/)?.[1];
    const rows = new Map<string, LocalItem>();
    if (data) {
        try {
            const items = JSON.parse(data)?.items;
            if (Array.isArray(items)) {
                for (const item of items) if (typeof item?.id === "string") rows.set(item.id, item);
            }
        } catch {
            // 書き込みが中断された HTML は引き継がない。
        }
    }
    return { rows, saved: timestamp(saved) };
}

function localUpdate(item: Item, snapshot: LocalSnapshot) {
    const previous = snapshot.rows.get(item.id);
    if (previous?.pending && previous.state === item.state && previous.goal === item.goal &&
        previous.evidence === item.evidence && previous.work === item.work &&
        previous.area === item.area && previous.plan === item.plan) {
        const at = previous.editedAt;
        if (typeof at === "string" && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\+09:00$/.test(at) &&
            Number.isFinite(Date.parse(at)) && at <= snapshot.saved) {
            return { editedAt: at, observed: !!previous.observed };
        }
        return { editedAt: snapshot.saved, observed: true };
    }
    return { editedAt: snapshot.saved, observed: !snapshot.rows.size };
}

function snapshotFor(target?: string) {
    const html = target && fs.existsSync(target) ? fs.readFileSync(target, "utf8") : "";
    return previousReport(html, fs.statSync(documentPath).mtime);
}

function renderHtml(template: string, report: Report, target?: string, history = progressHistory(report.items),
    benchmarks = readComparisons(), snapshot = snapshotFor(target)) {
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
        const files = target ? linkedDocuments(item.goal+"\n"+item.evidence, documentPath, target) : {};
        const record = history.records[item.id];
        if (record.pending) {
            const local = localUpdate(item, snapshot);
            return { ...item, files, ...record, ...local, updated: local.editedAt };
        }
        const updated = record.entries.find((entry: { kind: string }) => entry.kind !== "登録")?.at;
        return { ...item, files, ...record, updated };
    }));
    const unresolved = rankUpdates(report.legacy.unresolved.map(item =>
        ({ ...item, href: href("issues/items/" + item.id + ".md") })));
    const legacy = { ...report.legacy, unresolved };
    const { generated, head, dirty } = history;
    const benchmarkCommits = revisions(benchmarks.flatMap(table =>
        (table.perRow ?? (table.common ? [table.common] : [])).map(item => ({ evidence: item.versions }))));
    const comparisonLink = href(comparisonDocument);
    for (const table of benchmarks) {
        const conditions = table.perRow ?? (table.common ? [table.common] : []);
        const text = [table.purpose, table.scope, table.note, ...conditions.map(c => c.versions)].join("\n");
        const files = linkedDocuments(text, path.join(root, comparisonDocument), target);
        Object.assign(table, { files });
    }
    return template.replace(marker, () =>
        JSON.stringify({ ...report, items, legacy, generated, head, dirty, benchmarks, benchmarkCommits, comparisonLink }).replaceAll("<", "\\u003c"));
}

function checkedReport(source: string) {
    const dir = path.join(root, "issues");
    const { errors } = checkIssues(dir);
    if (errors.length) throw Error(errors.join("\n"));
    return reportFor(source, buildIndex(dir).issues);
}

const templatePath = path.join(__dirname, "implementation_progress.html");

function startProgressServer() {
    const { livePage, serveProgress } = require("./implementation_progress_server.cts");
    const { spawnSync }: typeof import("node:child_process") = require("node:child_process");
    const target = path.join(root, "tmp", "implementation_progress.html");
    fs.mkdirSync(path.dirname(target), { recursive: true });
    const read = livePage(() => [
        fs.readFileSync(documentPath, "utf8").replaceAll("\r\n", "\n"),
        fs.readFileSync(templatePath, "utf8"),
        fs.readFileSync(path.join(root, comparisonDocument), "utf8"),
        fs.statSync(path.join(root, "issues/index.json"), { bigint: true, throwIfNoEntry: false })?.mtimeNs.toString() ?? "",
        spawnSync("git", ["rev-parse", "--verify", "HEAD"], { cwd: root, windowsHide: true, encoding: "utf8" }).stdout ?? "",
    ], ([source, template, comparisons]: string[]) => {
        const report = checkedReport(source);
        const html = renderHtml(template, report, target, progressHistory(report.items), readComparisons(comparisons));
        fs.writeFileSync(target, html);
        return html;
    });
    read();
    serveProgress(read);
}

function main() {
    const { values } = parseArgs({ options: {
        serve: { type: "boolean" },
        write: { type: "boolean" }, check: { type: "boolean" }, json: { type: "boolean" }, html: { type: "string" },
    } });
    if (Object.keys(values).length > 1) throw Error("出力方法を一つ指定する。");
    if (values.serve) return startProgressServer();
    const raw = fs.readFileSync(documentPath, "utf8");
    const source = raw.replaceAll("\r\n", "\n");
    const report = checkedReport(source);
    const updated = refresh(source, report);
    if (values.write) {
        if (updated !== source) fs.writeFileSync(documentPath, raw.includes("\r\n") ? updated.replaceAll("\n", "\r\n") : updated);
    } else if (values.check) {
        if (updated !== source) throw Error("集計が古い。--write で更新する。");
        linkedDocuments(source, documentPath);
        const comparisons = fs.readFileSync(path.join(root, comparisonDocument), "utf8");
        linkedDocuments(comparisons, path.join(root, comparisonDocument));
        readComparisons(comparisons);
    } else if (values.json) {
        console.log(JSON.stringify(report, null, 2));
        return;
    } else if (values.html !== undefined) {
        const target = path.resolve(values.html);
        if (!target.endsWith(".html") || target === templatePath) {
            throw Error("出力先には別の .html ファイルを指定する。");
        }
        const template = fs.readFileSync(templatePath, "utf8");
        fs.mkdirSync(path.dirname(target), { recursive: true });
        fs.writeFileSync(target, renderHtml(template, report, target));
    }
    console.log(summary(report));
}

module.exports = { reportFor, refresh, renderHtml, performanceTables, previousReport };
if (require.main === module) {
    try {
        main();
    } catch (e) {
        console.error(e instanceof Error ? e.message : e);
        process.exitCode = 1;
    }
}

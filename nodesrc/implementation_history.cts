// 進捗表の登録日時と、その根拠に明記した実装のコミット日時を区別する。
const { spawnSync }: typeof import("node:child_process") = require("node:child_process");
const path: typeof import("node:path") = require("node:path");

type Commit = { hash: string; at: string; subject: string };
type RecordKind = "実装" | "判定" | "追加" | "登録";
type Entry = Commit & { kind: RecordKind };
type History = { entries: Entry[]; pending: boolean };
type Row = { id: string; evidence: string };
type ReadGit = (args: string[]) => string | null;

const doc = "doc/neplg2/implementation_progress.md";
const format = "--format=%H %ct %s";
const diffArgs = ["--no-color", "--no-ext-diff", "--no-textconv", "-U0"];
const jst = new Intl.DateTimeFormat("ja-JP", {
    timeZone: "Asia/Tokyo", year: "numeric", month: "2-digit", day: "2-digit",
    hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23",
});

function timestamp(date: Date) {
    return jst.format(date).replaceAll("/", "-").replace(" ", "T") + "+09:00";
}

function git(args: string[]) {
    const result = spawnSync("git", args, {
        cwd: path.resolve(__dirname, ".."), windowsHide: true, encoding: "utf8",
        maxBuffer: 8 * 1024 * 1024,
    });
    return result.status === 0 ? result.stdout : null;
}

function commitLine(line: string): Commit | undefined {
    const fields = line.match(/^([a-f0-9]{40}|[a-f0-9]{64}) (\d+) (.*)$/);
    if (!fields) return;
    const date = new Date(Number(fields[2]) * 1000);
    if (!Number.isFinite(date.getTime())) return;
    return { hash: fields[1], at: timestamp(date), subject: fields[3] };
}

function revisions(rows: Pick<Row, "evidence">[], read: ReadGit = git) {
    const refs = new Set<string>();
    for (const row of rows) {
        for (const [, ref] of row.evidence.matchAll(/`([a-f0-9]{7,40})`/g)) refs.add(ref);
    }
    if (!refs.size) return [];
    const show = (hashes: string[]) => read(["show", "-s", "--no-show-signature", format, ...hashes, "--"]);
    // 履歴の一部しか存在しない環境でも、解決できたコミットを表示する。
    const results = show([...refs]) ?? [...refs].map(ref => show([ref]) ?? "").join("\n");
    return results.split(/\r?\n/).map(commitLine).filter((x): x is Commit => !!x);
}

function progressHistory(rows: Row[], read: ReadGit = git, now = new Date()) {
    const generated = timestamp(now);
    const records: Record<string, History> = Object.fromEntries(
        rows.map(row => [row.id, { entries: [], pending: false }]),
    );
    const head = commitLine((read(["show", "-s", "--no-show-signature", format, "HEAD", "--"]) ?? "").trimEnd());
    if (!head) return { generated, head: null, dirty: null, records };

    const status = read(["status", "--porcelain", "--untracked-files=normal"]);
    const dirty = status === null ? null : status.length > 0;
    const changed = read(["diff", ...diffArgs, head.hash, "--", doc]);
    for (const [, id] of (changed ?? "").matchAll(/^\+\| ([A-Z]\d{2,}) \|/gm)) {
        if (records[id]) records[id].pending = true;
    }

    const refs = revisions(rows, read);
    for (const row of rows) {
        for (const [, ref] of row.evidence.matchAll(/`([a-f0-9]{7,40})`/g)) {
            const matches = refs.filter(commit => commit.hash.startsWith(ref));
            if (matches.length === 1) records[row.id].entries.push({ ...matches[0], kind: "実装" });
        }
    }

    // 変更行だけを一括取得し、表の行番号が変化しても ID で追跡する。
    const log = read(["log", "--first-parent", "--no-show-signature", format, ...diffArgs, head.hash, "--", doc]);
    let commit: Commit | undefined;
    let initial: string | undefined;
    const known = new Map<string, string>();
    for (const line of (log ?? "").split(/\r?\n/)) {
        const next = commitLine(line);
        if (next) {
            commit = next;
            known.clear();
            continue;
        }
        if (line === "+<!-- progress:start -->") initial = commit?.hash;
        const part = line.match(/^([+-])\| ([A-Z]\d{2,}) \|/);
        if (!part || !commit) continue;
        const [, sign, id] = part;
        const row = line.slice(1).replace(/\| (?:`[a-f0-9]{7,40}`、?)+。/g, "| ");
        if (sign === "-") known.set(id, row);
        else if (records[id] && known.get(id) !== row) {
            const entries = records[id].entries;
            const hash = commit.hash;
            if (!entries.some(e => e.hash === hash)) {
                entries.push({ ...commit, kind: known.has(id) ? "判定" : "登録" });
            }
        }
    }
    for (const { entries } of Object.values(records)) {
        // 表の初回登録には、それ以前の実装の完了時刻を割り当てられない。
        for (const entry of entries) {
            if (entry.kind === "登録" && initial && entry.hash !== initial) entry.kind = "追加";
        }
        entries.sort((a, b) => Number(a.kind === "登録") - Number(b.kind === "登録") || b.at.localeCompare(a.at));
    }
    return { generated, head, dirty, records };
}

module.exports = { progressHistory, revisions, timestamp };

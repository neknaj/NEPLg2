const { test }: typeof import("node:test") = require("node:test");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { reportFor, refresh, renderHtml } = require("./implementation_progress.cts");

const source = `基準日 2026-12-24
<!-- progress:start -->
<!-- progress:end -->
## 判定の根拠
### A　型検査
| A01 | 検証済み | 型を決定する。 | 型の比較例 |
| A02 | 一部対応 | 競合を示す。 | 診断位置が未確認 |
### B　生成
| B01 | 未着手 | 実行する。 | 生成器 |
| B02 | 未判定 | 値を返す。 | 入力境界 |
## 更新方法
更新する。
`;
const issues = [
    { id: "1", status: "fixed", priority: "P0", resolved: true },
    { id: "2", status: "wontfix", priority: "P1", resolved: true },
    { id: "3", status: "investigating", priority: "P1", resolved: false },
];

test("検証済みだけを数え、Issue の状態と分離する", () => {
    const report = reportFor(source, issues);
    assert.deepEqual(report.total, { 検証済み: 1, 一部対応: 1, 未着手: 1, 未判定: 1, total: 4, remaining: 3, percent: "25.0" });
    assert.equal(report.areas[0].percent, "50.0");
    assert.equal(report.areas[1].percent, "0.0");
    assert.equal(report.legacy.unresolved.length, 1);
    assert.deepEqual(report.legacy.byPriority, { P0: 0, P1: 1, P2: 0, P3: 0 });
    const updated = refresh(source, report);
    assert.equal(refresh(updated, reportFor(updated, issues)), updated);
    assert.equal(reportFor(source.replace("一部対応", "検証済み"), issues).total.percent, "50.0");
});

test("根拠の欠落、誤記、重複、分野の不一致を黙って除外しない", () => {
    for (const [key, value] of [
        ["型の比較例", ""], ["未判定", "完了"], ["A02", "A01"], ["B01", "A03"], ["2026-12-24", "2026-02-30"],
        ["<!-- progress:end -->", ""], ["| B02", "B02"], ["## 判定の根拠", "## 判定"],
    ]) assert.throws(() => reportFor(source.replace(key, value), issues), Error, key);
    assert.throws(() => reportFor(source, [{ ...issues[0], resolved: false }]), /矛盾/);
});

test("Issue の件名を HTML や置換パターンとして解釈しない", () => {
    const title = "</script><div>$&";
    const report = reportFor(source, [{ ...issues[2], title }]);
    const data = renderHtml("<!-- REPORT -->", report);
    assert.ok(!data.includes("<"));
    assert.equal(JSON.parse(data).legacy.unresolved[0].title, title);
});

const { progressHistory, timestamp } = require("./implementation_history.cts");

test("コミット時刻と HTML の生成時刻を独立に JST で表示する", () => {
    assert.equal(timestamp(new Date("2026-12-24T14:59:59Z")), "2026-12-24T23:59:59+09:00");
    assert.equal(timestamp(new Date("2026-12-24T15:00:00Z")), "2026-12-25T00:00:00+09:00");
    const before = "1".repeat(40), initial = "2".repeat(40), last = "3".repeat(40);
    const read = (args: string[]) => {
        if (args[0] === "show" && args.includes("HEAD")) return last + " 3600 update";
        if (args[0] === "show") return before + " 0 original";
        if (args[0] === "status") return " M doc/neplg2/implementation_progress.md";
        if (args[0] === "diff") return "-| A02 | old\n+| A02 | new";
        if (args[0] === "log") return [
            last + " 3600 update", "-| A02 | old", "+| A02 | new",
            initial + " 60 first", "+| A01 | new", "+| A02 | old",
        ].join("\n");
        throw Error(args.join(" "));
    };
    const rows = [{ id: "A01", evidence: "`111111111`" }, { id: "A02", evidence: "未確認" }];
    const history = progressHistory(rows, read, new Date("2026-12-25T15:20:13Z"));
    assert.equal(history.generated, "2026-12-26T00:20:13+09:00");
    assert.equal(history.head.hash, last);
    assert.equal(history.head.at, "1970-01-01T10:00:00+09:00");
    assert.equal(history.dirty, true);
    assert.equal(history.records.A01.pending, false);
    assert.equal(history.records.A01.entries[0].kind, "実装");
    assert.equal(history.records.A01.entries[0].hash, before);
    assert.equal(history.records.A01.entries[1].kind, "登録");
    assert.equal(history.records.A02.pending, true);
    assert.equal(history.records.A02.entries[0].kind, "判定");
    assert.equal(history.records.A02.entries[0].hash, last);
});

test("Git の履歴がないときは生成日時だけを表示し、コミットを推定しない", () => {
    const report = reportFor(source, issues);
    const history = progressHistory(report.items, () => null, new Date(0));
    const data = JSON.parse(renderHtml("<!-- REPORT -->", report, undefined, history));
    assert.equal(data.head, null);
    assert.equal(data.dirty, null);
    assert.equal(data.generated, "1970-01-01T09:00:00+09:00");
    assert.deepEqual(data.items[0].entries, []);
});

test("コミット件名に含まれる HTML をデータとして保持する", () => {
    const report = reportFor(source, issues);
    const title = "</script><img src=x>$&";
    const line = "a".repeat(40) + " 0 " + title;
    const read = (args: string[]) => args[0] === "show" ? line : "";
    const history = progressHistory(report.items, read);
    const data = renderHtml("<!-- REPORT -->", report, undefined, history);
    assert.ok(!data.includes("<"));
    assert.equal(JSON.parse(data).head.subject, title);
});

test("HTTP は進捗表と参照先だけを配信し、再生成した内容を返す", async () => {
    const { createProgressServer } = require("./implementation_progress_server.cts");
    const render = (label: string) => '<script type="application/json" id="data">' + JSON.stringify({
        label, items: [{ files: { test: "../nepl-core/tests/lexer.rs" } }],
        legacy: { unresolved: [] },
    }) + '</script>';
    let html = render("1");
    const server: import("node:http").Server = createProgressServer(() => html);
    await new Promise<void>((resolve, reject) => {
        server.once("error", reject);
        server.listen(0, "127.0.0.1", resolve);
    });
    try {
        const socket = server.address();
        assert.ok(socket && typeof socket !== "string");
        const url = "http://127.0.0.1:" + socket.port;
        const response = await fetch(url);
        assert.equal(response.status, 200);
        assert.equal(response.headers.get("cache-control"), "no-store");
        assert.equal(await response.text(), html);
        html = render("2");
        assert.equal(await (await fetch(url + "/tmp/implementation_progress.html")).text(), html);
        const code = await fetch(url + "/nepl-core/tests/lexer.rs");
        assert.equal(code.status, 200);
        assert.match(code.headers.get("content-type") || "", /^text\/plain/);
        assert.equal((await fetch(url + "/Cargo.toml")).status, 404);
        assert.equal((await fetch(url + "/", { method: "POST" })).status, 405);
    } finally {
        server.close();
    }
});

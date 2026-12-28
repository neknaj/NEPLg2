const { test }: typeof import("node:test") = require("node:test");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { reportFor, refresh, renderHtml, performanceTables, previousReport } = require("./implementation_progress.cts");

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

test("作業の種類は登録時期から独立し、分野をまたいで継承されない", () => {
    const text = source.replace("### A　型検査", "### A　型検査\n#### 新規実装")
        .replace("## 更新方法", "| B11 | 検証済み | 再検査 | 修正例 |\n### I　コンパイラ基盤\n#### 新規実装\n| I01 | 一部対応 | 検査 | 試験中 |\n## 更新方法");
    const report = reportFor(text, issues);
    assert.deepEqual(report.workGroups.map((g: typeof report.workGroups[number]) =>
        [g.work, g.total.total, g.total.検証済み]), [["修正", 3, 1], ["新規実装", 3, 1]]);
    assert.deepEqual(report.groups.map((g: typeof report.groups[number]) => g.total.total), [4, 2]);
    assert.equal(report.total.total, 6);
    const md = refresh(text, report);
    assert.equal(refresh(md, reportFor(md, issues)), md);
    assert.match(md, /### 修正進捗[\s\S]*### 新規実装進捗[\s\S]*### 当初の計画/);
    assert.throws(() => reportFor(text.replace("#### 新規実装", "#### 不明"), issues), /判定表/);
});

test("初版と追加項目を分け、分野ごとの件数には両区分を含める", () => {
    const text = source.replace("### B", "| A06 | 検証済み | 追加条件 | 確認した。 |\n### B");
    const report = reportFor(text, issues);
    assert.deepEqual(report.groups.map((g: typeof report.groups[number]) => [g.plan, g.total.total, g.total.検証済み]),
        [["当初の計画", 4, 1], ["追加項目", 1, 1]]);
    assert.equal(report.areas[0].total, 3);
    assert.equal(report.areas[0].検証済み, 2);
    assert.equal(report.total.total, 5);
    const updated = refresh(text, report);
    assert.match(updated, /### 当初の計画[\s\S]*\| 小計 \| 4 [\s\S]*### 追加項目[\s\S]*\| 小計 \| 1 /);
    assert.equal(refresh(updated, reportFor(updated, issues)), updated);
    assert.equal(reportFor(text.replace("確認した。", "再検査した。"), issues).items[2].plan, "追加項目");
    assert.equal(reportFor(source, issues).groups.length, 1);
});

test("根拠のリンクは同じディレクトリ、見出し、コードを含むラベルに対応する", () => {
    const { linkedDocuments, documentView } = require("./implementation_links.cts");
    const path: typeof import("node:path") = require("node:path");
    const source = path.resolve(__dirname, "../doc/neplg2/implementation_progress.md");
    const target = path.resolve(__dirname, "../tmp/implementation_progress.html");
    const local = "numeric_semantics.md", anchored = local+"#整数の幅は引数型から決定する";
    const files = linkedDocuments("[`u8` の演算]("+anchored+") [仕様]("+local+") `[例](missing.md)`", source, target);
    assert.equal(files[local], "../doc/neplg2/"+local);
    assert.equal(decodeURIComponent(files[anchored]), "../doc/neplg2/"+anchored);
    assert.equal(Object.keys(files).length, 2);
    assert.throws(() => linkedDocuments("[仕様](numeric_semantics.md#存在しない見出し)", source), /見出し/);
    assert.throws(() => linkedDocuments("[目次](../../tutorials/getting_started)", source), /ファイル/);
    const view = documentView("## `JSON` の処理\n<main>&\n```\n## 例\n```\n## JSON の処理", "例.md");
    assert.match(view, /id="json-の処理"/);
    assert.match(view, /id="json-の処理-1"/);
    assert.doesNotMatch(view, /id="例"/);
    assert.match(view, /&lt;main&gt;&amp;/);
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

test("初回登録以降に追加した項目は追加したコミットで比較する", () => {
    const initial = "a".repeat(40), added = "b".repeat(40);
    const read = (args: string[]) => {
        if (args[0] === "show") return added + " 10 add";
        if (args[0] === "log") return [
            added + " 10 add", "+| A02 | extra",
            initial + " 0 first", "+<!-- progress:start -->", "+| A01 | first",
        ].join("\n");
        return "";
    };
    const report = reportFor(source, issues);
    const history = progressHistory(report.items, read);
    const data = JSON.parse(renderHtml("<!-- REPORT -->", report, undefined, history));
    assert.equal(data.items[0].rank, undefined);
    assert.equal(data.items[1].rank, 0);
    assert.equal(data.items[1].entries[0].kind, "追加");
    assert.equal(data.items[1].entries[0].hash, added);
});

test("登録のみの行を除き、未コミット、直近の判定・実装の順に並べる", () => {
    const report = reportFor(source, issues);
    const entry = (kind: string, day: number) => ({ kind, at: "2026-12-2" + day + "T18:50:30+09:00" });
    const records = {
        A01: { entries: [entry("登録", 5)] },
        A02: { entries: [entry("実装", 1), entry("登録", 4)] },
        B01: { entries: [entry("判定", 3), entry("実装", 2)] },
        B02: { entries: [], pending: true },
    };
    const data = JSON.parse(renderHtml("<!-- REPORT -->", report, undefined, { records }));
    assert.deepEqual(data.items.map((x: { id: string }) => x.id), ["A01", "A02", "B01", "B02"]);
    assert.deepEqual(data.items.map((x: { rank?: number }) => x.rank), [undefined, 2, 1, 0]);
    assert.equal(data.items[2].updated, records.B01.entries[0].at);
});

test("未コミットの更新日時に過去のコミットを流用せず、内容が同じ行は日時を維持する", () => {
    const records = {
        A01: { entries: [{ kind: "判定", at: "2026-12-24T11:00:00+09:00" }], pending: true },
        A02: { entries: [], pending: true },
        B01: { entries: [] }, B02: { entries: [] },
    };
    const snapshot = (text: string, previous: string, second: number, data = records) => {
        const saved = new Date(Date.UTC(2026,11,28,0,0,second));
        const html = renderHtml("<!-- REPORT -->", reportFor(text, issues), undefined, { records: data }, [],
            previousReport(previous, saved));
        return { rows: JSON.parse(html).items, page: '<script type="application/json" id="data">'+html+'</script>' };
    };
    const first = snapshot(source, "", 1);
    assert.equal(first.rows[0].updated, "2026-12-28T09:00:01+09:00");
    assert.ok(first.rows[0].observed);
    const edit = source.replace("診断位置が未確認", "位置を照合中");
    const second = snapshot(edit, first.page, 2);
    assert.equal(second.rows[0].updated, first.rows[0].updated);
    assert.equal(second.rows[1].updated, "2026-12-28T09:00:02+09:00");
    assert.equal(second.rows[1].rank, 0);
    assert.equal(second.rows[1].observed, false);
    assert.deepEqual(snapshot(edit, second.page, 3).rows, second.rows);
    const committed = snapshot(edit, second.page, 4, { ...records, A01: { ...records.A01, pending: false } });
    assert.equal(committed.rows[0].updated, records.A01.entries[0].at);
    assert.equal(committed.rows[0].editedAt, undefined);
    assert.equal(committed.rows[1].updated, second.rows[1].updated);
    const partial = snapshot(edit, '<script type="application/json" id="data">{</script>', 5);
    assert.equal(partial.rows[1].observed, true);
    assert.equal(partial.rows[1].updated, "2026-12-28T09:00:05+09:00");
});

test("未解決 Issue は台帳の更新日で比較し、同日の行は台帳順を保つ", () => {
    const rows = ["2026-09-23", "2026-11-01", "2026-11-01"].map((updated, i) =>
        ({ ...issues[2], id: String(i), updated }));
    const report = reportFor(source, [...rows, issues[0]]);
    const history = progressHistory(report.items, () => null);
    const data = JSON.parse(renderHtml("<!-- REPORT -->", report, undefined, history));
    assert.deepEqual(data.legacy.unresolved.map((x: { rank: number }) => x.rank), [2, 0, 1]);
    assert.equal(data.legacy.unresolved[0].updated, rows[0].updated);
    assert.equal(data.items[0].rank, undefined);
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
        label, items: [{ files: { test: "../nepl-core/tests/lexer.rs",
            section: "../doc/neplg2/numeric_semantics.md#"+encodeURIComponent("整数の幅は引数型から決定する") } }],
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
        const etag = response.headers.get("etag");
        assert.ok(etag);
        const poll = () => fetch(url + "/?area=I", { method: "HEAD", headers: { "If-None-Match": etag } });
        assert.equal((await poll()).status, 304);
        html = render("2");
        const changed = await poll();
        assert.equal(changed.status, 200);
        assert.notEqual(changed.headers.get("etag"), etag);
        assert.equal(await changed.text(), "");
        assert.equal(await (await fetch(url + "/tmp/implementation_progress.html")).text(), html);
        const code = await fetch(url + "/nepl-core/tests/lexer.rs");
        assert.equal(code.status, 200);
        assert.match(code.headers.get("content-type") || "", /^text\/plain/);
        const doc = await fetch(url + "/doc/neplg2/numeric_semantics.md");
        assert.equal(doc.status, 200);
        assert.match(await doc.text(), /id="整数の幅は引数型から決定する"/);
        assert.equal((await fetch(url + "/Cargo.toml")).status, 404);
        assert.equal((await fetch(url + "/", { method: "POST" })).status, 405);
    } finally {
        server.close();
    }
});

test("進捗の再読み込みは同じ長さの変更を反映し、失敗した版を公開しない", async () => {
    const { livePage, createProgressServer } = require("./implementation_progress_server.cts");
    let source = "J02";
    let revision = "a";
    let builds = 0;
    const read = livePage(() => [source, revision], ([code, head]: string[]) => {
        ++builds;
        if (code === "?") throw Error("invalid row");
        const file = code === "J02" ? "lexer.rs" : "string.rs";
        return '<script type="application/json" id="data">' + JSON.stringify({
            code, head, items: [{ files: { test: "../nepl-core/tests/"+file } }], legacy: { unresolved: [] },
        }) + "</script>";
    });
    const server: import("node:http").Server = createProgressServer(read);
    await new Promise<void>((resolve, reject) => {
        server.once("error", reject);
        server.listen(0, "127.0.0.1", resolve);
    });
    try {
        const socket = server.address();
        assert.ok(socket && typeof socket !== "string");
        const url = "http://127.0.0.1:" + socket.port;
        const page = () => fetch(url + "/?area=J").then(response => response.text());
        const doc = (name: string) => fetch(url + "/nepl-core/tests/" + name, { method: "HEAD" });
        assert.match(await page(), /J02/);
        assert.equal((await doc("lexer.rs")).status, 200);
        assert.match(await page(), /J02/);
        assert.equal(builds, 1);
        source = "J03";
        assert.match(await page(), /J03/);
        assert.equal((await doc("lexer.rs")).status, 404);
        assert.equal((await doc("string.rs")).status, 200);
        revision = "b";
        assert.match(await page(), /"head":"b"/);
        assert.equal(builds, 3);
        source = "?";
        assert.throws(() => read(), /invalid row/);
        assert.match(read(false), /J03/);
        source = "J04";
        assert.match(await page(), /J04/);
        assert.equal(builds, 5);
    } finally {
        server.close();
    }
});

test("性能比較は単位と測定条件を保ち、欠けた列を検出する", () => {
    const md = [
        "# 性能比較", "", "## 出力", "",
        "| 入力 | 変更前 | 変更後 |", "| --- | ---: | ---: |", "| あ | 0.3 ms | 0.2 ms |",
        "", "各 6 回の中央値。", "", "## 測定方法", "", "Web 版を用いる。",
    ].join("\r\n");
    assert.deepEqual(performanceTables(md), [{
        title: "出力", columns: ["入力", "変更前", "変更後"],
        values: [["あ", "0.3 ms", "0.2 ms"]], note: "各 6 回の中央値。",
    }]);
    const compact = md.replace(/ *\| */g, "|");
    assert.deepEqual(performanceTables(compact), performanceTables(md));
    assert.deepEqual(performanceTables(compact.replace(/\|$/gm, "")), performanceTables(md));
    assert.throws(() => performanceTables(md.replace("0.3 ms |", "")), /列/);
});

test("測定日と比較対象を表ごと、または行ごとに検査する", () => {
    const body = "| 対象 | 変更前 | 変更後 |\n| --- | ---: | ---: |\n| 例 | 1 | 2 |";
    const header = "## 比較\n\n**測定日**　2026-12-27 00:35〜00:36\n\n**比較対象**　A → B\n";
    const [common] = performanceTables(header + body, true);
    assert.deepEqual(common.common, { measured: "2026-12-27 00:35〜00:36", versions: "A → B" });
    const rows = "## 比較\n|対象|後|測定日|比較対象|\n|---|---|---|---|\n|甲|5|2026-12-26|A → B|\n|乙|6|2026-12-27|C → D|";
    const [table] = performanceTables(rows, true);
    assert.deepEqual(table.columns, ["対象", "後"]);
    assert.deepEqual(table.values, [["甲", "5"], ["乙", "6"]]);
    assert.deepEqual(table.perRow, [
        { measured: "2026-12-26", versions: "A → B" },
        { measured: "2026-12-27", versions: "C → D" },
    ]);
    for (const input of ["## 比較\n"+body, rows.replace("12-26", "02-29"),
        rows.replace("C → D", "C"), header.replace("00:35", "24:00")+body,
        header.replace("測定日", "生成日")+body, header+rows.slice(rows.indexOf("|"))]) {
        assert.throws(() => performanceTables(input, true), /測定日/);
    }
});

test("比較の目的と適用範囲は分類ごとに必ず一組を保持する", () => {
    const meta = "**分類**　コンパイル\n**目的**　解析時間を測る。\n**有効な比較**　同じ入力の新旧を比べる。\n";
    const body = "**測定日**　2026-12-28\n**比較対象**　旧 → 新\n|入力|差|\n|---|---|\n|式|2 ms|";
    const [table] = performanceTables("## 解析\n"+meta+body, true);
    assert.equal(table.group, "コンパイル");
    assert.equal(table.purpose, "解析時間を測る。");
    assert.equal(table.scope, "同じ入力の新旧を比べる。");
    for (const broken of [meta+meta, meta.replace("解析時間を測る。", ""), meta.split("**有効な比較**")[0]]) {
        assert.throws(() => performanceTables("## 解析\n"+broken+body, true), /有効な比較/);
    }
});

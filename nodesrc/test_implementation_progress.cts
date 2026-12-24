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

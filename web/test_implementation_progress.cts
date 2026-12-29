// 実際の判定表からページを生成し、一覧と詳細にある全リンクの遷移先を照合する。
import type { Server } from "node:http";
import type { AddressInfo } from "node:net";
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { chromium }: typeof import("playwright-core") = require("playwright-core");
const { reportFor, renderHtml } = require("../nodesrc/implementation_progress.cts");
const { createProgressServer } = require("../nodesrc/implementation_progress_server.cts");

type Progress = {
    items: {
        id: string; state: string; work: string; plan: string; goal: string; evidence: string; files: Record<string, string>;
        pending?: boolean; editedAt?: string; entries: { hash: string; subject: string }[];
    }[];
    groups: { total: { total: number } }[];
    workGroups: { work: string; total: { total: number } }[];
};

let snapshot: string | undefined;
function progressPage(): string {
    if (snapshot !== undefined) return snapshot;
    const root = path.resolve(__dirname, "..");
    const source = fs.readFileSync(path.join(root, "doc/neplg2/implementation_progress.md"), "utf8");
    const template = fs.readFileSync(path.join(root, "nodesrc/implementation_progress.html"), "utf8");
    const report = reportFor(source.replaceAll("\r\n", "\n"));
    const html: unknown = renderHtml(template, report, path.join(root, "tmp/implementation_progress.html"));
    assert.ok(typeof html === "string");
    snapshot = html;
    return html;
}

test("自動更新は表示条件と選択を維持し、通信障害からの復旧後に新版だけを反映する", async t => {
    let html = progressPage();
    const server: Server = createProgressServer(() => html);
    await new Promise<void>((resolve, reject) => {
        server.once("error", reject);
        server.listen(0, "127.0.0.1", resolve);
    });
    t.after(() => server.close());
    const url = "http://127.0.0.1:" + (server.address() as AddressInfo).port + "/?area=I#I01";
    const browser = await chromium.launch(process.env.CHROME_PATH
        ? { executablePath: process.env.CHROME_PATH } : { channel: "chrome" });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1280, height: 620 } });
    const errors: string[] = [];
    let navigations = 0;
    page.on("pageerror", error => errors.push(error.message));
    page.on("request", request => {
        if (request.isNavigationRequest() && request.frame() === page.mainFrame()) ++navigations;
    });
    const poll = () => page.waitForResponse(res => res.request().method() === "HEAD");
    const first = poll();
    await page.goto(url);
    await page.locator("#byPlan").click();
    await page.locator("#byId").click();
    await page.locator("#expand").click();
    await page.locator("#updates > summary").click();
    await page.locator("#query").fill("I0");
    await page.locator('#items tr[data-id="I06"] td:first-child button').click();
    await page.locator("#query").focus();
    await page.evaluate(() => {
        document.querySelector<HTMLInputElement>("#query")!.setSelectionRange(1, 2);
        document.querySelector("#list")!.scrollTop = 87;
    });
    const view = () => page.evaluate(() => ({
        inputs: ["work", "plan", "area", "state", "query"].map(id=>(document.getElementById(id) as HTMLInputElement).value),
        buttons: ["byPlan", "byId", "expand"].map(id=>document.getElementById(id)!.getAttribute("aria-pressed")),
        selected: document.getElementById("selectedId")!.textContent,
        recent: document.querySelector<HTMLDetailsElement>("#updates")!.open,
        scroll: document.querySelector("#list")!.scrollTop,
        focus: document.activeElement?.id,
        caret: document.querySelector<HTMLInputElement>("#query")!.selectionStart,
    }));
    const before = await view();
    assert.equal(before.selected, "I06");
    assert.ok(before.scroll > 0);
    assert.equal((await first).status(), 304);
    assert.equal(navigations, 1);
    let unavailable = true;
    await page.route("**/*", route => unavailable && route.request().method() === "HEAD"
        ? route.fulfill({ status: 503 }) : route.continue());
    const failed = poll();
    await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
    assert.equal((await failed).status(), 503);
    assert.deepEqual(await view(), before);
    unavailable = false;
    html = html.replace("<main>", '<main data-ready="updated">');
    await page.waitForSelector('main[data-ready="updated"]');
    assert.deepEqual(await view(), before);
    assert.equal(page.url(), url);
    assert.equal(navigations, 2);
    assert.deepEqual(errors, []);
});

async function checkComparisonPage(page: import("playwright-core").Page, url: string) {
    const dialog = page.locator("#performance");
    const group = dialog.locator("#comparisonGroup");
    const table = dialog.locator("#comparisonTable");
    const previous = dialog.locator("#comparisonPrevious");
    const next = dialog.locator("#comparisonNext");
    await page.goto(url + "/comparison");
    await dialog.waitFor({ state: "visible" });
    assert.equal(await page.title(), "NEPLg2.1 性能比較");
    assert.equal(await dialog.locator("#comparisonHome").getAttribute("href"), "/");
    assert.equal(await dialog.locator("#comparisonPage").isVisible(), false);
    assert.equal(await dialog.locator("#comparisonClose").isVisible(), false);

    const report = await dialog.evaluate(node => {
        type Benchmark = {
            group: string; title: string; purpose: string; scope: string; note?: string;
            files: Record<string, string>; columns: string[]; values: string[][];
        };
        const tables: Benchmark[] = JSON.parse(document.getElementById("data")!.textContent!).benchmarks;
        const sections = Array.from(node.querySelectorAll<HTMLElement>(".benchmark"));
        if (sections.length !== tables.length || sections.some(section => section.hidden)) throw Error("全表の表示");
        const links = new Set<string>();
        let speed = 0, time = 0;
        for (const [index, data] of tables.entries()) {
            const section = sections[index];
            const check = (selector: string, text: string) => {
                const plain = text.replace(/\[([^\]]+)\]\([^)]+\)/g, "$1").replaceAll("`", "");
                if (!plain || section.querySelector(selector)?.textContent !== plain) {
                    throw Error(data.title + " " + selector);
                }
            };
            check(".classification", data.group);
            check("h3", data.title);
            check(".purpose", data.purpose);
            check(".scope", data.scope);
            if (data.note) check(".note > span", data.note);
            const refs = Array.from(section.querySelectorAll<HTMLAnchorElement>("a:not(.revision)"));
            for (const path of Object.values(data.files)) {
                if (!refs.some(link => link.getAttribute("href") === path)) throw Error(data.title + " " + path);
                links.add(path);
            }
            const rows = section.querySelector("table")!.tBodies[0].rows;
            if (rows.length !== data.values.length) throw Error(data.title);
            for (const [i, values] of data.values.entries()) {
                if (rows[i].cells.length !== values.length) throw Error(data.title + " 列数");
                for (let j = 1; j < values.length; j++) {
                    const cell = rows[i].cells[j];
                    const ratio = values[j].match(/^(\d+(?:\.\d+)?)\s*倍$/);
                    const marked = data.columns[j] === "速度比" && ratio && Number(ratio[1]) !== 1;
                    const expected = marked ? Number(ratio![1]) > 1 ? "faster" : "slower" : undefined;
                    if (cell.dataset.change !== expected) throw Error(data.title + " " + values[j]);
                    if (marked) speed++;
                    if (data.columns[j] === "時間比" && ratio) time++;
                }
            }
        }
        return { entries: tables.map(({ group, title }) => ({ group, title })), links: [...links], speed, time };
    });
    assert.ok(report.speed > 0 && report.time > 0);
    assert.ok(report.links.length > 0);
    for (const ref of report.links) {
        const link = new URL(ref, page.url());
        if (link.origin !== url) continue;
        const response = await page.request.head(link.href);
        assert.equal(response.status(), 200, ref);
        await response.dispose();
    }
    for (const width of [320, 420, 720, 1280]) {
        await page.setViewportSize({ width, height: 720 });
        const layout = await dialog.evaluate(node => {
            const blocks = [node, ...node.querySelectorAll(
                "#comparisonHeader, #comparisonTools, #comparisonBody, .benchmark, .purpose, .scope, .note")];
            return {
                width: node.getBoundingClientRect().width,
                overflow: blocks.filter(el => el.scrollWidth > el.clientWidth + 1).map(el => el.id || el.className),
                scrollable: [...node.querySelectorAll(".measures")].some(el => el.scrollWidth > el.clientWidth + 1),
            };
        });
        assert.ok(layout.width >= width * 0.96, "専用ページの幅 " + width);
        assert.deepEqual(layout.overflow, [], "比較表の幅 " + width);
        if (width === 320) assert.equal(layout.scrollable, true);
    }

    const groups = [...new Set(report.entries.map(entry => entry.group))];
    const titles = (name: string) => report.entries.filter(e => !name || e.group === name).map(e => e.title);
    const options = (select: typeof group) => select.locator("option").evaluateAll(nodes =>
        nodes.map(node => (node as HTMLOptionElement).value));
    assert.deepEqual(await options(group), ["", ...groups]);
    for (const name of [...groups, ""]) {
        await group.selectOption({ value: name });
        assert.deepEqual(await options(table), titles(name));
        assert.equal(await dialog.locator(".benchmark:not([hidden])").count(), titles(name).length);
        assert.equal(await previous.isDisabled(), true);
        assert.equal(await next.isDisabled(), titles(name).length === 1);
    }

    await page.setViewportSize({ width: 320, height: 640 });
    await page.goto(url + "/#performance");
    await dialog.waitFor({ state: "visible" });
    assert.equal(await dialog.locator("#comparisonHome").isVisible(), false);
    const selected = groups.find(name => titles(name).length >= 2);
    assert.ok(selected);
    const list = titles(selected);
    await group.selectOption({ value: selected });
    await next.click();
    assert.equal(await table.inputValue(), list[1]);
    await previous.click();
    assert.equal(await table.inputValue(), list[0]);
    await table.selectOption({ index: list.length - 1 });
    assert.equal(await next.isDisabled(), true);
    const last = list.at(-1)!;
    assert.equal(await table.inputValue(), last);
    assert.equal(await dialog.locator("#comparisonPosition").textContent(), list.length + " / " + list.length);
    const active = dialog.locator(".benchmark:not([hidden])").last();
    const inView = () => active.evaluate(el => {
        const box = el.getBoundingClientRect();
        const viewport = document.getElementById("comparisonBody")!.getBoundingClientRect();
        return box.top >= viewport.top - 1 && box.top < viewport.bottom;
    });
    assert.equal(await inView(), true);
    await dialog.locator("#comparisonPage").click();
    await page.waitForURL(location => location.pathname === "/comparison");
    await dialog.waitFor({ state: "visible" });
    assert.equal(await group.inputValue(), selected);
    assert.equal(await table.inputValue(), last);
    assert.equal(await inView(), true);
    await page.reload();
    assert.equal(await table.inputValue(), last);
    await dialog.locator("#comparisonHome").click();
    await page.waitForURL(url + "/");
    await dialog.waitFor({ state: "hidden" });
}

test("修正と新規実装を計画と分野から独立して絞り込み、判定根拠の文書と節を開く", async t => {
    const html = progressPage();
    const server: Server = createProgressServer(() => html);
    await new Promise<void>((resolve, reject) => {
        server.once("error", reject);
        server.listen(0, "127.0.0.1", resolve);
    });
    t.after(() => server.close());
    const url = "http://127.0.0.1:" + (server.address() as AddressInfo).port;
    const browser = await chromium.launch(process.env.CHROME_PATH
        ? { executablePath: process.env.CHROME_PATH } : { channel: "chrome" });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1280, height: 820 } });
    const errors: string[] = [];
    page.on("pageerror", error => errors.push(error.message));
    await page.goto(url);
    const audit = await page.evaluate(() => {
        function element<T extends HTMLElement = HTMLElement>(selector: string): T {
            const node = document.querySelector<T>(selector);
            if (!node) throw Error(selector);
            return node;
        }
        const report: Progress = JSON.parse(element("#data").textContent!);
        const countGrids = () => Array.from(document.querySelectorAll("#plans table"), table => table.querySelectorAll(".cell").length);
        const workGrids = countGrids();
        const latest = document.querySelectorAll("#plans .activity time");
        if (latest.length && Array.from(latest).some(x => !x.getAttribute("datetime"))) throw Error("作業別の更新日時");
        const pending = report.items.filter(x => x.pending);
        for (const item of pending) {
            const tr = element("#items tr[data-id=" + item.id + "]");
            const time = element<HTMLTimeElement>("#items tr[data-id=" + item.id + "] .recent time");
            if (time.dateTime !== item.editedAt || tr.querySelector(".recent a.revision")) throw Error("未コミットの更新日時 "+item.id);
        }
        const headings = Array.from(document.querySelectorAll("#plans h2 button"), b => b.textContent);
        if (document.title !== "NEPLg2.1 作業進捗" || headings.join("/") !== "修正進捗/新規実装進捗") throw Error(document.title);
        if (element("#items").querySelectorAll(".work").length !== report.items.length) throw Error("作業の分類");
        element("#plans h2:last-of-type button").click();
        const features = element<HTMLTableSectionElement>("#items").rows.length;
        element("#byPlan").click();
        const grids = countGrids();
        element("#plans h2:last-of-type button").click();
        const selected = Array.from(document.querySelectorAll<HTMLTableRowElement>("#items tr"), row=>row.dataset.id).sort();
        const expectedIds = report.items.filter(x=>x.work==="新規実装" && x.plan==="追加項目").map(x=>x.id).sort();
        if (!selected.some(id=>id?.startsWith("C")) || !selected.some(id=>id?.startsWith("I"))) throw Error("標準ライブラリとコンパイラ基盤");
        element("#byWork").click();
        const activeFilter = element("#plans h2:last-of-type button").getAttribute("aria-pressed");
        if (activeFilter!=="true" || element("#plans .cell[aria-current=true]").classList.contains("dim")) throw Error("絞り込みと選択");
        element("#reset").click();
        element("#shortcuts button:last-child").click();
        const compiler = Array.from(document.querySelectorAll<HTMLTableRowElement>("#items tr"), row=>row.dataset.id);
        if (compiler.length !== report.items.filter(x=>x.id.startsWith("I")).length || compiler.some(id=>!id?.startsWith("I"))) throw Error("コンパイラ基盤");
        element("#reset").click();
        element("#byPlan").click();
        const allRows = element<HTMLTableSectionElement>("#items");
        const targets = new Set<string>();
        const mismatches: string[] = [];
        let linkCount = 0;
        const commits = new Set<string>();
        element("#expand").click();
        for (const cell of document.querySelectorAll<HTMLButtonElement>("#plans .cell")) {
            cell.click();
            const id = element("#selectedId").textContent;
            const item = report.items.find(x => x.id === id);
            if (!item || !cell.title.startsWith(item.id)) throw Error(cell.title);
            const expected = Array.from((item.goal + "\n" + item.evidence).matchAll(/\[([^\]\n]+)\]\(([^)\n]+)\)/g));
            for (const selector of ["footer", "#items tr[data-id=" + id + "]"]) {
                const links = element(selector).querySelectorAll<HTMLAnchorElement>("a:not(.revision)");
                if (links.length !== expected.length) mismatches.push(item.id + " " + selector);
                links.forEach((link, i) => {
                    const match = expected[i];
                    if (!match || link.textContent !== match[1].replaceAll("`", "") ||
                        link.getAttribute("href") !== (item.files[match[2]] || match[2])) {
                        mismatches.push(item.id + " " + link.outerHTML);
                    }
                    if (link.origin === location.origin) targets.add(link.href);
                });
            }
            for (const entry of item.entries) {
                const ref = "#commit-" + entry.hash;
                const link = element<HTMLAnchorElement>('#records a[href="' + ref + '"]');
                if (commits.has(ref)) continue;
                commits.add(ref);
                link.click();
                const dialog = element<HTMLDialogElement>("#revisionDialog");
                if (!dialog.open || element("#subject").textContent !== entry.subject ||
                    element("#fullHash").textContent !== entry.hash) mismatches.push(item.id + " " + ref);
                dialog.close();
            }
            for (const [, prefix] of item.evidence.matchAll(/`([0-9a-f]{7,40})`/g)) {
                const record = item.entries.find(entry => entry.hash.startsWith(prefix));
                if (!record) throw Error(item.id + " " + prefix);
                element('#evidence a[href="#commit-' + record.hash + '"]');
            }
            linkCount += expected.length;
        }
        element("#plans h2:last-of-type button").click();
        const added = allRows.rows.length;
        element("#reset").click();
        const total = allRows.rows.length;
        const badges = allRows.querySelectorAll(".addition").length;
        if (document.querySelector("#legacy, #older")) throw Error("旧台帳の表示が残っている");
        element("#remaining").click();
        const remaining = Array.from(allRows.rows, row => row.dataset.id).sort();
        const expectedRemaining = report.items.filter(item => item.state !== "検証済み").map(item => item.id).sort();
        if (element<HTMLSelectElement>("#state").value !== "残る項目") throw Error("状態の同期");
        element("#current").click();
        if (element<HTMLSelectElement>("#state").value) throw Error("全項目の再表示");
        element("#addedMap .cell").click();
        return {
            workGrids, workExpected: report.workGroups.map(group => group.total.total), features, selected, expectedIds,
            grids, expected: report.groups.map(group => group.total.total), added, total, badges,
            remaining, expectedRemaining, restored: allRows.rows.length,
            mismatches, targets: Array.from(targets), linkCount, commits: commits.size,
        };
    });
    assert.deepEqual(audit.mismatches, []);
    assert.deepEqual(audit.grids, audit.expected);
    assert.deepEqual(audit.workGrids, audit.workExpected);
    assert.equal(audit.features, audit.workGrids[1]);
    assert.deepEqual(audit.selected, audit.expectedIds);
    assert.equal(audit.added, audit.grids[1]);
    assert.equal(audit.badges, audit.added);
    assert.equal(audit.total, audit.grids[0] + audit.grids[1]);
    assert.deepEqual(audit.remaining, audit.expectedRemaining);
    assert.equal(audit.restored, audit.total);
    assert.ok(audit.linkCount > 0);
    const documents = new Set<string>();
    let sections = 0;
    for (const href of audit.targets) {
        const dest = new URL(href);
        if (dest.hash) {
            assert.ok((await page.goto(href))?.ok() ?? page.url() === href, href);
            assert.equal(await page.locator(":target").getAttribute("id", { timeout: 3000 }),
                decodeURIComponent(dest.hash.slice(1)), href);
            sections++;
        }
        dest.hash = "";
        if (!documents.has(dest.href)) {
            const response = await page.request.get(dest.href);
            assert.equal(response.status(), 200, dest.href);
            await response.dispose();
            documents.add(dest.href);
        }
    }
    t.diagnostic("文書リンク " + audit.linkCount + " 件、節 " + sections + " 件、残る項目 " + audit.remaining.length + " 件、コミット " + audit.commits + " 件");
    for (const area of ["I", "J", "K", "L"]) {
        await page.goto(url + "/?area=" + area);
        const rows = page.locator('#items tr[data-id^="' + area + '"]');
        assert.ok(await rows.count() > 0);
        assert.equal(await page.locator('#items tr:not([data-id^="' + area + '"])').count(), 0);
        const text = (await rows.allTextContents()).join("\n");
        if (area === "J") {
            for (const term of ["nepl check --watch", "nepl jit", "ホットリロード"]) assert.ok(text.includes(term), term);
        }
        if (area === "L") {
            for (const term of ["高階関数", "間接呼び出し", "クロージャ", "再構築"]) assert.ok(text.includes(term), term);
        }
        if (area === "K") {
            for (const term of ["Wasm", "x86", "AMD64", "Arm", "AArch64", "RISC-V"]) assert.ok(text.includes(term), term);
        }
    }
    await page.goto(url + "/#L01");
    assert.equal(await page.locator("#selectedId").textContent(), "L01");
    assert.equal(await page.locator('#items tr[aria-current="true"]').getAttribute("data-id"), "L01");
    await page.goto(url + "/?area=I#L03");
    assert.equal(await page.locator("#selectedId").textContent(), "L03");
    assert.equal(await page.locator('#items tr[aria-current="true"]').getAttribute("data-id"), "L03");
    await page.goto(url);
    for (const width of [1280, 960, 720, 420, 320]) {
        await page.setViewportSize({ width, height: 820 });
        assert.deepEqual(await page.evaluate(() =>
            Array.from(document.querySelectorAll("body, aside, #workspace, #list"))
                .filter(node => node.scrollWidth > node.clientWidth + 1)
                .map(node => node.id || node.tagName)), [], "幅 " + width);
    }
    await page.locator("#compare").click();
    const dialog = page.locator("#performance");
    await dialog.waitFor({state:"visible"});
    const source = await dialog.locator("#comparisonSource").getAttribute("href");
    assert.ok(source && source.endsWith("/doc/neplg2/performance_comparison.md"));
    const link = await page.request.get(new URL(source, page.url()).href);
    assert.equal(link.status(), 200);
    assert.match(await link.text(), /測定日/);
    await link.dispose();
    for (const width of [320, 720, 1280]) {
        await page.setViewportSize({width, height:820});
        const result = await dialog.evaluate(node => {
            const tables = Array.from(node.querySelectorAll("table"));
            const missing = tables.filter(table => {
                const common = table.querySelector("caption .measured");
                return [...table.tBodies[0].rows].some(row => {
                    const stamp = common || row.querySelector("th .measured");
                    return !stamp?.textContent?.includes("測定日 20") ||
                        !stamp.parentElement?.textContent?.includes("→");
                });
            });
            return {count:tables.length, missing:missing.length, overflow:node.scrollWidth > node.clientWidth+1};
        });
        assert.ok(result.count >= 13);
        assert.equal(result.missing, 0);
        assert.equal(result.overflow, false);
    }
    const refs = dialog.locator(".comparison a.revision");
    assert.ok(await refs.count() > 0);
    for (const ref of await refs.all()) {
        const href = await ref.getAttribute("href");
        await ref.click();
        assert.equal(await page.locator("#fullHash").textContent(), href?.slice("#commit-".length));
        await page.keyboard.press("Escape");
        assert.equal(await dialog.isVisible(), true);
    }
    // ビルド名もコード表記になる。コミットを指す表記はすべてリンクとして開ける。
    const codeLabels = await dialog.locator(".comparison code").allTextContents();
    assert.deepEqual(codeLabels.filter(label => /^[0-9a-f]{7,40}$/i.test(label)), []);
    await page.keyboard.press("Escape");
    await dialog.waitFor({state:"hidden"});
    await t.test("性能比較の分類、表間の移動、専用表示", () => checkComparisonPage(page, url));
    assert.deepEqual(errors, []);
});

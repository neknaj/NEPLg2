import { strict as assert } from "node:assert";
import { test } from "node:test";
import { chromium, type Page } from "playwright-core";
import { workspace, update } from "../nodesrc/live_fixture.mts";

function snapshot(page: Page) {
    return page.evaluate(() => {
        const read = (id: string) => Number(document.getElementById(id)!.textContent);
        return {
            state: read("state"), output: read("value"), revision: read("revision"), frame: read("frame"),
            graph: document.querySelector("canvas")!.toDataURL(),
            overflow: document.documentElement.scrollWidth > innerWidth,
        };
    });
}

test("GUI の描画中は検査に成功した版だけをフレームの境界で反映する", async t => {
    const { child, replace, write } = workspace(t);
    const files = ["更新.nepl", "draw.rpn"];
    write(files[0], update("add x 1"));
    write(files[1], "x 2 *");
    const watch = child("check", "--watch", "--verbose", ...files);
    await watch.log(/^ready 1 checked=2 reused=0 changed=2$/);
    const view = child("jit", "--gui", "--interval", "16");
    const url = await view.output(/^http:\/\/127\.0\.0\.1:\d+\/$/);
    const browser = await chromium.launch({ channel: "chrome", headless: true });
    try {
        const errors: string[] = [];
        const page = await browser.newPage({ viewport: { width: 1120, height: 840 } });
        page.on("pageerror", error => errors.push(String(error)));
        await page.goto(url, { waitUntil: "domcontentloaded" });
        await page.waitForFunction(() => Number(document.getElementById("frame")!.textContent) >= 3);
        assert.equal(await page.innerText("#files"), files.join(" → "));
        await page.click("#pause");
        const first = await snapshot(page);
        assert.equal(first.overflow, false);
        assert.equal(first.revision, 1);
        assert.equal(first.state, first.frame);
        assert.equal(first.output, 2 * first.state);

        replace(files[0], update("add x true"));
        await watch.log(/^rejected 2$/);
        replace(files[1], "x 3 *");
        await page.locator('#status[data-phase="error"]').filter({ hasText: "版 3" }).waitFor();
        assert.ok((await page.innerText("#error")).trim().length);
        const second = await browser.newPage();
        await second.goto(url, { waitUntil: "domcontentloaded" });
        await second.locator('#status[data-phase="error"]').waitFor();
        assert.equal(await second.innerText("#frame"), "0");
        assert.equal(await second.isDisabled("#pause"), true);
        await second.close();
        await page.click("#step");
        const old = await snapshot(page);
        assert.equal(old.revision, 1);
        assert.equal(old.state, first.state + 1);
        assert.equal(old.output, 2 * old.state);

        replace(files[0], update("add x 5"));
        await page.locator('#status[data-phase="ready"]').filter({ hasText: "版 4" }).waitFor();
        assert.equal(await page.isHidden("#error"), true);
        assert.equal(await page.innerText("#revision"), "1");
        await page.click("#step");
        const next = await snapshot(page);
        assert.equal(next.revision, 4);
        assert.equal(next.frame, first.frame + 2);
        assert.equal(next.state, old.state + 5);
        assert.equal(next.output, 3 * next.state);
        assert.notEqual(next.graph, old.graph);
        await page.setViewportSize({ width: 320, height: 720 });
        assert.equal((await snapshot(page)).overflow, false);
        await page.click("#reset");
        assert.equal(await page.innerText("#state"), "0");
        assert.equal(await page.innerText("#frame"), "0");
        await page.click("#pause");
        await page.waitForFunction(() => Number(document.getElementById("frame")!.textContent) >= 3);
        replace(files[0], update("add x 2"));
        await page.waitForFunction(() => document.getElementById("revision")!.textContent === "5");
        const running = await snapshot(page);
        assert.equal(running.output, 3 * running.state);
        assert.ok(running.state > running.frame * 2);
        assert.deepEqual(errors, []);
    } finally {
        await browser.close();
    }
});

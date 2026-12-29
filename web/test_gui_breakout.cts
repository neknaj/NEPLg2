// 公開版と同じ操作でゲームを起動し、入力と衝突の結果を表示画素から検査する。
import type { Page } from "playwright-core";
import type { AddressInfo } from "node:net";
import type { PlaygroundFixture } from "./playground_fixture.cts";

const { chromium }: typeof import("playwright-core") = require("playwright-core");
const { serve, openPlayground }: PlaygroundFixture = require("./playground_fixture.cts");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");

async function play(page: Page) {
    const canvas = page.locator('.gui-floating-window .gui-preview-canvas');
    await page.evaluate(() => window.panelManager.openFileInFocusedEditor('/examples/gui_breakout.nepl'));
    await page.locator('#run-button').click();
    await canvas.waitFor({ timeout: 300000 });
    await page.waitForFunction(() => document.activeElement === document.querySelector('.gui-preview-canvas'));
    assert.equal(await page.locator('.gui-window-title').textContent(), 'NEPLg2 Breakout');
    const board = await page.evaluateHandle(() => {
        const screen = document.querySelector<HTMLCanvasElement>('.gui-preview-canvas')!;
        const context = screen.getContext('2d')!;
        return {
            paddle() {
                const row = context.getImageData(0, 436, screen.width, 1).data;
                for (let i = 0; i < row.length; i += 4) {
                    if (row[i] === 109 && row[i + 1] === 244 && row[i + 2] === 201) return i / 4;
                }
                return -1;
            },
            bricks() {
                const row = context.getImageData(0, 167, screen.width, 1).data;
                return Array.from({ length: 10 }, (_, i) => row[(57 + 62 * i) * 4] === 52);
            },
        };
    });
    const center = 282;
    assert.equal(await board.evaluate(b => b.paddle()), center);
    await page.keyboard.down('ArrowLeft');
    await page.waitForFunction(b => b.paddle() >= 0 && b.paddle() < 282, board);
    await page.keyboard.up('ArrowLeft');
    await page.keyboard.press('r');
    await page.waitForFunction(b => b.paddle() === 282, board);
    await page.keyboard.down('d');
    await page.waitForFunction(b => b.paddle() > 282, board);
    await page.keyboard.up('d');
    await canvas.hover({ position: { x: 176, y: 290 } });
    await page.waitForFunction(b => Math.abs(b.paddle() - 122) <= 1, board);
    await page.keyboard.press('r');
    await page.waitForFunction(b => b.paddle() === 282, board);
    assert.ok((await board.evaluate(b => b.bricks())).every(Boolean));
    await page.keyboard.press('Space');
    await page.waitForFunction(b => !b.bricks()[7], board);
    await page.keyboard.press('p');
    assert.deepEqual(await board.evaluate(b => b.bricks()), Array.from({ length: 10 }, (_, i) => i !== 7));
    await page.keyboard.press('r');
    await page.waitForFunction(b => b.bricks().every(Boolean), board);
    await board.dispose();

    await page.locator('.gui-window-titlebar').dblclick();
    await page.waitForFunction(() => document.querySelector<HTMLCanvasElement>('.gui-preview-canvas')!.width > 672);
    await page.setViewportSize({ width: 408, height: 800 });
    await page.waitForFunction(() => {
        const screen = document.querySelector<HTMLCanvasElement>('.gui-preview-canvas')!;
        return screen.width <= 408 && screen.height > screen.width && screen.width === screen.clientWidth;
    });
    await page.locator('.gui-window-control.is-close').click();
    await canvas.waitFor({ state: 'detached' });
    console.log('Breakout keyboard, pointer, collision, reset, resize and close passed');
}

async function main() {
    const url = process.env.NEPL_PLAYGROUND_URL;
    const server = url ? null : serve(process.env.NEPL_DIST ?? 'dist');
    if (server) await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
    const endpoint = url ?? 'http://127.0.0.1:' + (server!.address() as AddressInfo).port + '/NEPLg2/';
    const browser = await chromium.launch({ channel: 'chrome', headless: true });
    try {
        const page = await browser.newPage({ viewport: { width: 1380, height: 860 } });
        const errors: string[] = [];
        page.on('pageerror', error => errors.push(error.message));
        await openPlayground(page, endpoint);
        await play(page);
        assert.deepEqual(errors, []);
    } finally {
        await browser.close();
        server?.close();
    }
}

main().catch(error => { console.error(error); process.exitCode = 1; });

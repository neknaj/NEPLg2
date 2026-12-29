// 画面の再構築と実際のキー入力を含む Playground の回帰検査。
import type { Page } from "playwright-core";
import type { AddressInfo } from "node:net";
import type { PlaygroundFixture } from "./playground_fixture.cts";

const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { chromium }: typeof import("playwright-core") = require("playwright-core");
const { serve, openPlayground }: PlaygroundFixture = require("./playground_fixture.cts");

async function painted(page: Page) {
    await page.evaluate(() => new Promise<void>(resolve =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
}

async function viewport(page: Page) {
    await painted(page);
    return page.evaluate(() => {
        const pane = window.panelManager.getFirstEditorRuntime();
        const editor = pane.editor.getRawEditor() as any;
        const scroll = editor.canvas.closest('.editor-scroll');
        const list = document.querySelector('.explorer-content')!;
        return {
            top: scroll.scrollTop, left: scroll.scrollLeft, explorer: list.scrollTop,
            x: editor.scrollX, y: editor.scrollY, cursor: editor.cursor, height: editor.geom.lineHeight,
            last: scroll.scrollHeight - scroll.clientHeight,
            width: scroll.scrollWidth - scroll.clientWidth,
            focus: document.activeElement?.className,
            color: editor.colors.background,
        };
    });
}

async function scrolling(page: Page) {
    await page.evaluate(() => window.panelManager.openFileInFocusedEditor('/examples/nm.nepl'));
    await page.waitForFunction(() => window.panelManager.getFirstEditorRuntime().editor.getRawEditor().text.includes('nm_help'));
    const doc = await page.evaluate(() => {
        const editor = window.panelManager.getFirstEditorRuntime().editor.getRawEditor() as any;
        const kinds = new Set<string>(editor.tokensByLine.flat().map((t: any) => t.type));
        return [...kinds].filter(k => k.startsWith('doc-') && editor.colors.tokenColors[k]);
    });
    for (const type of ['doc-marker', 'doc-key', 'doc-option', 'doc-string', 'doc-ruby', 'doc-code', 'doc-heading']) {
        assert.ok(doc.includes(type), type);
    }
    const canvas = page.locator('.canvas-container canvas').first();
    await canvas.hover({ position: { x: 100, y: 44 } });
    await page.mouse.wheel(0, 683);
    await page.waitForFunction(() => document.querySelector('.editor-scroll')!.scrollTop >= 680);
    const initial = await viewport(page);
    assert.equal(initial.y, 683);
    assert.equal(initial.top, initial.y);
    assert.equal(initial.cursor, 0);
    await page.evaluate(() => {
        document.querySelector('.explorer-content')!.scrollTop = 140;
        (window.panelManager as any).redraw();
    });
    await page.setViewportSize({ width: 1200, height: 760 });
    const resized = await viewport(page);
    assert.equal(resized.top, initial.top);
    assert.equal(resized.y, initial.y);
    assert.equal(resized.explorer, 140);
    assert.equal(resized.focus, 'hidden-input');
    await page.keyboard.down('Control');
    await page.mouse.wheel(0, -120);
    await page.keyboard.up('Control');
    const zoom = await viewport(page);
    assert.ok(zoom.height > initial.height);
    assert.ok(Math.abs(zoom.y / zoom.height - initial.y / initial.height) < 0.1);
    await page.evaluate(() => {
        const panel = window.panelManager;
        (panel.getFirstEditorRuntime() as any).tabManager.activeTab.isPermanent = true;
        panel.openFileInFocusedEditor('/examples/fib.nepl');
    });
    await painted(page);
    await page.evaluate(() => window.panelManager.openFileInFocusedEditor('/examples/nm.nepl'));
    const reopened = await viewport(page);
    assert.equal(reopened.top, zoom.top);
    assert.equal(reopened.y, zoom.y);
    await canvas.hover({ position: { x: 100, y: 44 } });
    await page.mouse.wheel(0, 80000);
    await page.waitForFunction(() => {
        const scroll = document.querySelector('.editor-scroll')!;
        return scroll.scrollTop === scroll.scrollHeight - scroll.clientHeight;
    });
    const end = await viewport(page);
    assert.equal(end.y, end.last);
    assert.ok(end.last > initial.top);
    console.log('Scroll', initial.top, resized.explorer, zoom.top, end.last, doc);
}

async function input(page: Page) {
    const menu = page.locator('.popup-menu:not(.hidden)');
    async function reset(text = '') {
        await page.evaluate(value => {
            const runtime = window.panelManager.getFirstEditorRuntime();
            runtime.editor.replaceDocument({ path: '/edit.nepl', text: value, editable: true });
            (runtime.editor.getRawEditor() as any).focus();
        }, text);
        await painted(page);
    }
    const body = () => page.evaluate(() => window.panelManager.getFirstEditorRuntime().editor.getRawEditor().text);
    const press = (key: string) => page.keyboard.press(key);
    const enter = async (text: string) => {
        await reset();
        await page.keyboard.insertText(text);
        await painted(page);
    };
    for (const key of ['Tab', 'Enter', 'mouse']) {
        await enter('#imp');
        await menu.locator('li.selected').waitFor({timeout: 5000});
        assert.match(await menu.innerText(), /#import/);
        if (key === 'mouse') await menu.locator('li.selected').click();
        else await press(key);
        assert.equal(await body(), '#import');
        await press('Control+z');
        assert.equal(await body(), '#imp');
    }
    await reset('#imXYZ');
    for (let n = 0; n < 3; n++) await press('ArrowRight');
    await page.keyboard.insertText('p');
    await menu.locator('li.selected').waitFor({timeout: 5000});
    await press('Tab');
    assert.equal(await body(), '#import');
    for (const text of [' ', '// #imp', '//: #imp', '"#imp', '#import', 'let ']) {
        await enter(text);
        assert.equal(await menu.count(), 0, text);
    }
    await enter('#');
    await press('Backspace');
    await painted(page);
    assert.equal(await menu.count(), 0);
    assert.equal(await body(), '');
    for (const [source, next] of [
        ['// note', '// '], ['    //: sample', '    //: '], ['//:|     fn', '//:|     '],
        ['/// summary', '/// '], ['let v 1 // note', '// '], ['let url "https://example.org"', ''],
        ['    let s "//:"', '    '], ['    match v:', '        '],
    ]) {
        await enter(source);
        await press('Enter');
        assert.equal(await body(), source + '\n' + next);
    }
    await reset('w'.repeat(500));
    await press('Control+End');
    const wide = await viewport(page);
    assert.ok(wide.left > 0 && Math.abs(wide.x - wide.left) < 1);
    await press('Control+Home');
    assert.equal((await viewport(page)).left, 0);
    await reset('short');
    assert.equal((await viewport(page)).width, 0);
    console.log('Input and horizontal scrolling passed');
}

async function tabbar(page: Page) {
    const initial = await page.locator('.tabbar').first().evaluate(bar => bar.getBoundingClientRect().height);
    await page.evaluate(() => {
        const panel = window.panelManager;
        const tabs = (panel.getFirstEditorRuntime() as any).tabManager;
        const { vfs } = panel.getFocusedTerminalRuntime().terminal.shell;
        for (let i = 0; i < 8; i++) {
            if (tabs.activeTab) tabs.activeTab.isPermanent = true;
            const path = '/tab-' + 'long-name-'.repeat(i === 7 ? 8 : 2) + i + '.nepl';
            vfs.writeFile(path, '');
            panel.openFileInFocusedEditor(path);
        }
    });
    for (const width of [1260, 770, 320, 675, 1180]) {
        await page.setViewportSize({ width, height: 800 });
        await painted(page);
        const box = await page.locator('.tabbar').first().evaluate(bar => {
            const frame = bar.getBoundingClientRect();
            const tab = bar.querySelector('.tab.active')!;
            const rect = tab.getBoundingClientRect();
            const title = tab.querySelector('.tab-title')!.getBoundingClientRect();
            const close = tab.querySelector('.tab-close')!.getBoundingClientRect();
            return {
                height: frame.height, overflow: bar.scrollWidth > bar.clientWidth,
                top: rect.top - frame.top, bottom: frame.top + bar.clientHeight - rect.bottom,
                left: rect.left - frame.left, right: frame.right - rect.right,
                content: Math.min(title.top, close.top) >= rect.top && Math.max(title.bottom, close.bottom) <= rect.bottom,
            };
        });
        assert.equal(box.height, initial);
        assert.ok(box.overflow && box.content && box.top >= 0 && box.bottom >= -1, JSON.stringify(box));
        assert.ok(box.left >= -1 && box.right >= -1, JSON.stringify(box));
    }
    console.log('Tab height and selection across overflow and resize passed');
}

async function modes(page: Page) {
    const theme = page.locator('#theme-button');
    assert.equal((await viewport(page)).color, '#000');
    await theme.click();
    assert.equal((await viewport(page)).color, '#fff');
    for (const width of [1231, 1101, 1001, 760, 390, 320]) {
        await page.setViewportSize({ width, height: 810 });
        await painted(page);
        const layout = await page.evaluate(() => {
            const app = document.querySelector('.app-header')!;
            const scroll = document.querySelector('.editor-scroll')!;
            return [app.scrollWidth - app.clientWidth, scroll.clientWidth, scroll.clientHeight];
        });
        assert.ok(layout[0] <= 1 && layout[1] > 160 && layout[2] > 48, width + ' ' + layout);
    }
    const split = page.locator('.pane-split.split-h').first();
    const y = (await split.boundingBox())!.y;
    await split.press('ArrowDown');
    await painted(page);
    assert.ok((await split.boundingBox())!.y > y);
    await page.locator('#tools-button').click();
    await theme.click();
    assert.equal((await viewport(page)).color, '#000');
    console.log('Dark and light themes, narrow layouts and separator passed');
}

async function main() {
    const url = process.env.NEPL_PLAYGROUND_URL;
    const server = url ? null : serve(process.env.NEPL_DIST ?? 'dist');
    if (server) await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
    const endpoint = url ?? 'http://127.0.0.1:' + (server!.address() as AddressInfo).port + '/NEPLg2/';
    const browser = await chromium.launch({
        channel: 'chrome', headless: true, ignoreDefaultArgs: ['--hide-scrollbars'],
    });
    try {
        const page = await browser.newPage({ viewport: { width: 1260, height: 780 }, deviceScaleFactor: 2 });
        const errors: string[] = [];
        page.on('pageerror', error => errors.push(error.message));
        page.setDefaultTimeout(90000);
        await openPlayground(page, endpoint);
        await scrolling(page);
        await input(page);
        await modes(page);
        await tabbar(page);
        assert.deepEqual(errors, []);
    } finally {
        await browser.close();
        server?.close();
    }
}

main().catch(error => { console.error(error); process.exitCode = 1; });

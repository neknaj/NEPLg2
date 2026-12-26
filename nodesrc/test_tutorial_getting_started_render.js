#!/usr/bin/env node

// trunk build 後に実行する。--browser を付けると Chrome でルビの表示位置も調べる。
const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { parseNmdAst } = require('./parser.js');

const root = path.resolve(__dirname, '..');
const input = path.join(root, 'tutorials', 'getting_started');
const names = fs.readdirSync(input).filter(name => name.endsWith('.n.md')).sort();
const pages = names.map(name => name.replace(/\.n\.md$/, '.html'));

function collectRubies(node, pairs) {
    if (!node || typeof node !== 'object') return;
    if (node.type === 'ruby') {
        pairs.push([node.base[0].text, node.ruby[0].text]);
        return;
    }
    for (const child of Object.values(node)) collectRubies(child, pairs);
}

function checkPage(file, index, play) {
    const html = fs.readFileSync(file, 'utf8');
    const main = html.match(/<main>([\s\S]+?)<\/main>/)?.[1];
    assert.ok(main, file);
    const expected = [];
    collectRubies(parseNmdAst(fs.readFileSync(path.join(input, names[index]), 'utf8')), expected);
    const ruby = /<ruby class="nm-ruby"><rb>([^<]+)<\/rb><rt>([^<]+)<\/rt><\/ruby>/g;
    assert.deepEqual(Array.from(main.matchAll(ruby), m => [m[1], m[2]]), expected, file);
    assert.doesNotMatch(html.match(/<title>([^<]+)<\/title>/)?.[1] || '', /\[\p{Script=Han}+\/[ぁ-ゖー]+\]/u);
    if (index === 0) {
        const links = Array.from(main.matchAll(/<a href="([^"]+)">/g), m => m[1]);
        assert.deepEqual(links, pages.slice(1), file);
    }
    if (play) {
        const toc = Array.from(html.matchAll(/<a class="toc-link[^"]*" href="([^"]+)">([^<]+)<\/a>/g));
        assert.deepEqual(toc.map(m => m[1]), pages, file);
        for (const [, , label] of toc) assert.doesNotMatch(label, /\[\p{Script=Han}+\/[ぁ-ゖー]+\]/u);
    }
    return expected.length;
}

async function checkLayout(browser, files) {
    const page = await browser.newPage({ javaScriptEnabled: false });
    try {
        for (const width of [1280, 390]) {
            await page.setViewportSize({ width, height: 900 });
            for (const { file, count } of files) {
                await page.goto(pathToFileURL(file).href, { waitUntil: 'load' });
                const layout = await page.evaluate(async () => {
                    document.body.getBoundingClientRect();
                    await document.fonts.ready;
                    const visible = Array.from(document.querySelectorAll('main ruby.nm-ruby')).filter(ruby => {
                        const base = ruby.querySelector('rb').getBoundingClientRect();
                        const reading = ruby.querySelector('rt').getBoundingClientRect();
                        return base.width && base.height && reading.width && reading.height
                            && reading.top < base.top && reading.right > 0 && reading.left < window.innerWidth;
                    });
                    return { count: visible.length, width: document.documentElement.scrollWidth };
                });
                assert.deepEqual(layout, { count, width }, file);
            }
        }
    } finally {
        await page.close();
    }
}

async function run() {
    const parent = path.resolve(os.tmpdir());
    const output = fs.mkdtempSync(path.join(parent, 'nepl-tutorial-'));
    try {
        const dirs = ['html', 'html_play'].map(format => path.join(output, format));
        execFileSync(process.execPath, [
            path.join(__dirname, 'cli.js'), '-i', input,
            '-o', 'html=' + dirs[0], '-o', 'html_play=' + dirs[1],
        ], { cwd: root, stdio: 'inherit' });
        const files = [];
        for (const dir of dirs) {
            pages.forEach((name, i) => {
                const file = path.join(dir, name);
                files.push({ file, count: checkPage(file, i, dir === dirs[1]) });
            });
        }
        if (process.argv.includes('--browser')) {
            const { chromium } = require('../web/node_modules/playwright-core');
            const browser = await chromium.launch({ channel: 'chrome' });
            try {
                await checkLayout(browser, files);
            } finally {
                await browser.close();
            }
        }
        console.log('getting_started HTML and playground rendering passed');
    } finally {
        assert.equal(path.dirname(output), parent);
        fs.rmSync(output, { recursive: true, force: true });
    }
}

run().catch(error => {
    console.error(error);
    process.exitCode = 1;
});

#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const { test } = require("node:test");
const { findCompilerDistDir, loadCompilerFromCandidates } = require("./compiler_loader");
const { candidateDistDirs } = require("./util_paths");

function writeCompilerPair(dir, hash, date) {
    fs.mkdirSync(dir, { recursive: true });
    const jsPath = path.join(dir, `nepl-web-${hash}.js`);
    const wasmPath = path.join(dir, `nepl-web-${hash}_bg.wasm`);
    fs.writeFileSync(jsPath, "export function initSync() {}\n", "utf8");
    fs.writeFileSync(wasmPath, "");
    fs.utimesSync(jsPath, date, date);
    fs.utimesSync(wasmPath, date, date);
}

function temporaryDirectory(t) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "nepl-compiler-loader-dist-"));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    return root;
}

test("同一ハッシュの成果物と明示した出力先の優先順位", t => {
    const root = temporaryDirectory(t);
    const oldDist = path.join(root, "dist");
    const newDist = path.join(root, "web", "dist");
    writeCompilerPair(oldDist, "old", new Date("2026-01-01T00:00:00Z"));
    writeCompilerPair(newDist, "new", new Date("2026-02-01T00:00:00Z"));

    const selected = findCompilerDistDir([oldDist, newDist]);
    assert.ok(selected, "compiler dist should be selected");
    assert.equal(selected.distDir, newDist);
    assert.equal(selected.pair.jsFile, "nepl-web-new.js");
    assert.equal(selected.pair.wasmFile, "nepl-web-new_bg.wasm");

    const previous = process.env.NEPL_DIST;
    try {
        process.env.NEPL_DIST = oldDist;
        assert.equal(findCompilerDistDir(candidateDistDirs(newDist)).distDir, oldDist);
        process.env.NEPL_DIST = path.join(root, "missing");
        assert.equal(findCompilerDistDir(candidateDistDirs(newDist)), null);
        fs.renameSync(selected.pair.wasmPath, path.join(newDist, "nepl-web-other_bg.wasm"));
        process.env.NEPL_DIST = newDist;
        assert.equal(findCompilerDistDir(candidateDistDirs(oldDist)), null);
        assert.equal(findCompilerDistDir([newDist, oldDist]).distDir, oldDist);
    } finally {
        if (previous === undefined) delete process.env.NEPL_DIST;
        else process.env.NEPL_DIST = previous;
    }
});

const jsLink = '<link rel="modulepreload" href="/NEPLg2/nepl-web-abc.js" crossorigin="anonymous">';
const wasmLink = '<link rel="preload" href="/NEPLg2/nepl-web-def_bg.wasm" as="fetch" type="application/wasm">';

function writeIndex(dir, links) {
    fs.writeFileSync(path.join(dir, "index.html"), "<html><head>" + links + "</head></html>", "utf8");
}

test("Trunk の独立したハッシュと同一 JS に対する Wasm の更新", async t => {
    const dir = temporaryDirectory(t);
    fs.writeFileSync(path.join(dir, "package.json"), '{"type":"module"}');
    fs.writeFileSync(path.join(dir, "nepl-web-abc.js"), `
        export let compiled;
        export function initSync({ module }) { compiled ??= module[0]; }
    `);
    fs.writeFileSync(path.join(dir, "nepl-web-def_bg.wasm"), Buffer.from([1]));
    writeIndex(dir, jsLink + wasmLink);
    const first = await loadCompilerFromCandidates([dir]);
    assert.equal(first.meta.jsFile, "nepl-web-abc.js");
    assert.equal(first.meta.wasmFile, "nepl-web-def_bg.wasm");
    assert.equal(first.api.compiled, 1);

    writeCompilerPair(dir, "stale", new Date(Date.now() + 60_000));
    fs.writeFileSync(path.join(dir, "nepl-web-ghi_bg.wasm"), Buffer.from([2]));
    writeIndex(dir, '<link rel="modulepreload" href="/NEPLg2/snippets/helper.js">' +
        "<link href='nepl-web-ghi_bg.wasm' rel='preload'>" +
        "<link rel=modulepreload href=nepl-web-abc.js>");
    const second = await loadCompilerFromCandidates([dir]);
    assert.equal(second.meta.wasmFile, "nepl-web-ghi_bg.wasm");
    assert.equal(second.api.compiled, 2);
    assert.equal((await loadCompilerFromCandidates([dir])).api, second.api);
});

test("不完全な参照、別の公開先および複数候補の拒否", async t => {
    const dir = temporaryDirectory(t);
    writeCompilerPair(dir, "stale", new Date());
    fs.writeFileSync(path.join(dir, "nepl-web-abc.js"), "");
    fs.writeFileSync(path.join(dir, "nepl-web-def_bg.wasm"), "");
    for (const links of [
        jsLink, wasmLink,
        jsLink + wasmLink.replace("NEPLg2", "other"),
        jsLink + wasmLink.replace("def", "missing"),
        jsLink + wasmLink + jsLink.replace("abc", "stale"),
        jsLink + wasmLink + wasmLink.replace("def", "stale"),
    ]) {
        writeIndex(dir, links);
        assert.equal(findCompilerDistDir([dir]), null, links);
    }
    await assert.rejects(loadCompilerFromCandidates([dir]), /compiler artifacts were not found/);
});

#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '..');
const relPath = 'stdlib/core/cast.nepl';
const src = fs.readFileSync(path.join(repoRoot, relPath), 'utf8');

const forbiddenPhrases = [
    ['generic main-use title', '\u4e3b\u306a\u7528\u9014'],
    ['predefined-process placeholder', '\u5b9a\u7fa9\u6e08\u307f\u51e6\u7406'],
    ['thin-wrapper placeholder', '\u8584\u3044\u30e9\u30c3\u30d1'],
    ['move-and-rebind placeholder', '\u518d\u5229\u7528\u6642\u306f\u675f\u7e1b\u3057\u76f4'],
];

for (const [label, phrase] of forbiddenPhrases) {
    assert.equal(src.includes(phrase), false, `${relPath} must not contain generated doc boilerplate: ${label}`);
}

const prose = src.split(/\r?\n/).filter(line => line.startsWith('//:'))
    .join('\n').replace(/\[([^\[\]/]+)\/[^\]]+\]/gu, '$1');
for (const [from, to] of [['i32', 'f32'], ['f32', 'i32']]) {
    assert.ok(prose.includes(`cast は ${from} を ${to} に数値変換する`));
    assert.ok(prose.includes(`bitcast_${from}_to_${to} は ${from} のビット列を ${to} として再解釈する`));
}
assert.match(prose, /`true` を 1、`false` を 0/);
assert.match(prose, /0xff.+下位 8 ビット/);
assert.match(prose, /NaN.+範囲外.+トラップ/);
assert.match(src, /^\/\/: neplg2:test\r?$/m, 'cast needs an executable example');

console.log('stdlib core/cast doc boilerplate regression passed');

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

function documentedOperations(file, source) {
    for (const [label, phrase] of forbiddenPhrases) {
        assert.equal(source.includes(phrase), false, `${file} must not contain generated doc boilerplate: ${label}`);
    }
    assert.match(source, /^\/\/: neplg2:test\r?$/m, `${file} needs an executable example`);
    return source.split(/\r?\n/).filter(line => line.startsWith('//:'))
        .join('\n').replace(/\[([^\[\]/]+)\/[^\]]+\]/gu, '$1').replace(/`/g, '');
}

const prose = documentedOperations(relPath, src);
const bitsPath = 'stdlib/core/math/convert/reinterpret.nepl';
const signednessPath = 'stdlib/core/cast/signedness.nepl';
const charPath = 'stdlib/core/cast/char.nepl';
const character = documentedOperations(charPath, fs.readFileSync(path.join(repoRoot, charPath), 'utf8'));
const bits = documentedOperations(bitsPath, fs.readFileSync(path.join(repoRoot, bitsPath), 'utf8'));
const signedness = documentedOperations(signednessPath, fs.readFileSync(path.join(repoRoot, signednessPath), 'utf8'));
for (const [from, to] of [['i32', 'f32'], ['f32', 'i32'], ['i64', 'f64'], ['f64', 'i64']]) {
    assert.ok(prose.includes(`cast は ${from} を ${to} に数値変換する`));
    assert.ok(bits.includes(`bitcast は ${from} のビット列を ${to} として解釈する`));
}
for (const [from, to] of [['i32', 'u32'], ['u32', 'i32'], ['i64', 'u64'], ['u64', 'i64']]) {
    assert.ok(signedness.includes(`cast は ${from} を ${to} に変換する`));
}
assert.match(signedness, /全ビットを保持し、符号の解釈だけを変える/);
for (const [from, to] of [['i128', 'u128'], ['u128', 'i128']]) {
    assert.ok(prose.includes(`cast は ${from} を ${to} に変換する`));
}
assert.match(prose, /true を 1、false を 0/);
assert.match(prose, /0xff.+下位 8 ビット/);
assert.match(prose, /NaN.+範囲外.+トラップ/);

assert.match(character, /cast は char を i32 に変換する/);
assert.match(character, /cast は i32 を char に変換する/);
assert.match(character, /char_from_i32_result/);

console.log('stdlib core/cast doc boilerplate regression passed');

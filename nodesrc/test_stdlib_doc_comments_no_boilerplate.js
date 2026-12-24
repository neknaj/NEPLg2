#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '..');

const targetFiles = [
    'stdlib/core/field.nepl',
    'stdlib/nm/html_gen.nepl',
    'stdlib/core/rand/xorshift32.nepl',
    'stdlib/alloc/hash/fnv1a32.nepl',
    'stdlib/alloc/collections/vec/sort.nepl',
];

const forbiddenPhrases = [
    ['generic main-use title', '\u4e3b\u306a\u7528\u9014'],
    ['predefined-process placeholder', '\u5b9a\u7fa9\u6e08\u307f\u51e6\u7406'],
    ['thin-wrapper placeholder', '\u8584\u3044\u30e9\u30c3\u30d1'],
    ['move-and-rebind placeholder', '\u518d\u5229\u7528\u6642\u306f\u675f\u7e1b\u3057\u76f4'],
    ['body-processing placeholder', '\u672c\u4f53\u51e6\u7406\u306b\u6e96\u3058\u307e\u3059'],
];

for (const relPath of targetFiles) {
    const src = fs.readFileSync(path.join(repoRoot, relPath), 'utf8');
    for (const [label, phrase] of forbiddenPhrases) {
        assert.equal(
            src.includes(phrase),
            false,
            `${relPath} must not contain generated doc boilerplate: ${label}`,
        );
    }
}

const fieldSource = fs.readFileSync(path.join(repoRoot, 'stdlib/core/field.nepl'), 'utf8');
const fieldDocs = fieldSource.split(/^pub fn /m);
for (const [index, name] of ['get', 'get_ref', 'put'].entries()) {
    const heading = `//: ${name}:`;
    assert.ok(fieldDocs[index].includes(heading), `missing documentation for ${name}`);
    const block = fieldDocs[index].split(heading).at(-1);
    assert.match(fieldDocs[index + 1], new RegExp(`^${name}\\s`));
    assert.match(block, /^\/\/: neplg2:test\r?\n\/\/: ret: \d+/m, `${name} needs an executable example`);
    assert.match(block, new RegExp(`^//: +.*\\b${name}\\s`, 'm'), `example must call ${name}`);
}
assert.match(fieldDocs[2], /\/\/: diag_code: type\.assignment\.mismatch/);

const requiredTopics = {
    'stdlib/nm/html_gen.nepl': [
        /escape_html/,
        /URL.*CSS/,
        /`Vec Node`/,
        /code fence.*escape_html/i,
    ],
    'stdlib/core/rand/xorshift32.nepl': [
        /seed 0.*固定点/,
        /x \^= x << 13; x \^= x >> 17; x \^= x << 5/,
        /暗号.*安全/,
    ],
    'stdlib/alloc/hash/fnv1a32.nepl': [
        /0x811c9dc5/,
        /\(hash xor byte\) \* 16777619/,
        /暗号用途.*DoS/,
    ],
    'stdlib/alloc/collections/vec/sort.nepl': [
        /`Vec`.*in-place/,
        /Lomuto quick sort/,
        /stable sort.*sort_merge/,
        /heap sort.*O\(n log n\).*O\(1\)/,
        /MemPtr.*公開しません/,
    ],
};

for (const [relPath, topics] of Object.entries(requiredTopics)) {
    const docs = fs.readFileSync(path.join(repoRoot, relPath), 'utf8')
        .split(/\r?\n/)
        .filter(line => line.startsWith('//:'))
        .join('\n')
        .replace(/\[([^\]\n/]+)\/[ぁ-ゖー]+\]/gu, '$1');
    for (const topic of topics) {
        assert.match(docs, topic, `${relPath} must document ${topic}`);
    }
}

console.log('stdlib doc comment boilerplate regression passed');

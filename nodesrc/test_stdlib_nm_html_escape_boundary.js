#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '..');

function read(relPath) {
    return fs.readFileSync(path.join(repoRoot, relPath), 'utf8');
}

const escape = read('stdlib/nm/html_escape.nepl');
assert.match(escape, /^#import "alloc\/string\/escape" as text$/m);
assert.doesNotMatch(escape, /^#import "core\/mem/m);

for (const file of ['html_gen.nepl', 'html_inline.nepl']) {
    const code = read('stdlib/nm/' + file).replace(/^\/\/.*$/gm, '');
    assert.match(code, /^#import "\.\/html_escape" as html$/m, file);
    assert.match(code, /\bhtml::escape\b/, file);
    assert.doesNotMatch(code, /\bcode_sb\b|\bescape_html\b|^(?:pub\s+)?fn\s+replacement\b/m, file);
}
console.log('stdlib nm html escape boundary regression passed');

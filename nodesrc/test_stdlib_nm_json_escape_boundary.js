#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '..');

function read(relPath) {
    return fs.readFileSync(path.join(repoRoot, relPath), 'utf8');
}

const escape = read('stdlib/alloc/encoding/json/escape.nepl');
assert.match(escape, /^#import "alloc\/string\/escape" as text$/m);
assert.doesNotMatch(escape, /\bMemPtr\b|\bload(?:_u8)?\b|\bstring_data_ptr\b|\bmem_ptr_addr\b|^#import "core\/mem/m);
assert.equal(fs.existsSync(path.join(repoRoot, 'stdlib/nm/json_escape.nepl')), false);

for (const file of ['parser/document.nepl', 'parser/json_inline.nepl']) {
    const code = read('stdlib/nm/' + file).replace(/^\/\/.*$/gm, '');
    assert.match(code, /^#import "alloc\/encoding\/json\/escape" as json$/m, file);
    assert.match(code, /\bjson::escape\b/, file);
    assert.doesNotMatch(code, /\bcode_sb\b|\bjson_escape_byte_into\b/, file);
}
console.log('stdlib nm json escape boundary regression passed');

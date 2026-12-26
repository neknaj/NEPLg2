#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { stripNeplComments } = require('./source_policy/stdlib_builder_owner');

const repoRoot = path.resolve(__dirname, '..');
const rootRelPath = 'stdlib/alloc/string.nepl';
const strRelPath = 'stdlib/core/str.nepl';
const root = stripNeplComments(fs.readFileSync(path.join(repoRoot, rootRelPath), 'utf8'));
const str = stripNeplComments(fs.readFileSync(path.join(repoRoot, strRelPath), 'utf8'));

assert.match(root, /pub\s+#import\s+"core\/str"\s+as\s+\*/);
assert.doesNotMatch(str, /\bpub\s+#import\b/, 'implementation details must stay private');
assert.doesNotMatch(str, /#import\s+"(?:alloc|std|platforms)\//);

const exported = [...str.matchAll(/^pub\s+fn\s+(\w+)/gm)].map(m => m[1]).sort();
const queries = [
    'len', 'byte_at', 'eq', 'ne', 'find', 'starts_with', 'starts_with_at', 'ends_with',
    'range_eq', 'is_char_boundary', 'is_ascii_space', 'is_ascii_space_at',
];
for (const name of queries) {
    assert.equal(exported.filter(fn => fn === name).length, 1, name);
    assert.doesNotMatch(root, new RegExp('^(?:pub\\s+)?fn\\s+' + name + '\\b', 'm'));
}
assert.doesNotMatch(str, /\bpub\s+fn\s+\w*(?:unchecked|addr|raw)\w*\b/);
assert.doesNotMatch(str, /\bpub\s+fn\s+str_(?:eq|find|starts_with|byte_len|ends_with|range_eq)\b/);
assert.doesNotMatch(str, /#intrinsic\s+"unreachable"|\b(?:alloc_raw|dealloc_raw|unwrap)\b/);

console.log('core/str search boundary regression passed');
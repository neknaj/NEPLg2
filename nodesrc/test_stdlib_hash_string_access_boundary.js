#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '..');
function source(relPath) {
    return fs.readFileSync(path.join(repoRoot, relPath), 'utf8')
        .split(/\r?\n/).filter(line => !line.trimStart().startsWith('//')).join('\n');
}

for (const name of ['hash', 'hash_key']) {
    const text = source(`stdlib/core/traits/${name}.nepl`);
    assert.match(text, /#import\s+"core\/hash\/hash32"\s+as\s+primitive/);
    assert.doesNotMatch(text, /#import\s+"alloc\/|byte_at|hash_bytes_loop|hashkey_bytes_loop/);
    for (const type of ['str', 'bool', 'u8', 'i32', 'i64']) {
        const signature = `fn\\s+hash32\\s+%fn\\s+${type}\\s+i32\\s+\\\\self:\\s+primitive::hash32\\s+self\\b`;
        assert.match(text, new RegExp(signature), `${name} must use the common hash for ${type}`);
    }
}

const hash = source('stdlib/core/hash/hash32.nepl');
assert.match(hash, /#import\s+"core\/str"\s+as\s+text/);
assert.match(hash, /fnv::update\s+s\s+0\s+text::len\s+s/);
assert.doesNotMatch(hash, /#import\s+"alloc\//);

const fnv = source('stdlib/core/hash/fnv1a32.nepl');
assert.match(fnv, /#import\s+"core\/str"\s+as\s+text/);
assert.match(fnv, /text::byte_at_or\s+source\s+index\s+-1[\s\S]*if\s+lt\s+byte\s+0:[\s\S]*else:[\s\S]*step\s+hash\s+byte/);
assert.doesNotMatch(fnv, /#import\s+"alloc\/|\bload(?:_u8)?\b|str_addr/);

assert.match(source('stdlib/tests/hash.n.md'), /#import\s+"core\/str"\s+as\s+string/);
console.log('stdlib hash string access boundary regression passed');

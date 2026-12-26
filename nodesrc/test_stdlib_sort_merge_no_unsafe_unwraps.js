#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { stripNeplComments } = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const facadePath = 'stdlib/alloc/collections/vec/sort/merge.nepl';
const apiPath = 'stdlib/alloc/collections/vec/sort/merge/api.nepl';
const facadeSrc = sourceWithoutComments(facadePath);
const apiSrc = sourceWithoutComments(apiPath);
const overloads = apiSrc.split(/(?=^pub fn )/m).filter(body => /^pub fn sort_merge\s/.test(body));
assert.equal(overloads.length, 2);
assert.ok(overloads.some(body => body.includes('%impure fn &Vec .T Result unit StdErrorKind')));
assert.ok(overloads.some(body => body.includes('%impure fn Vec .T Result Vec .T VecSortError .T')));

const forbidden = [
    /\bunwrap\b/,
    /\bunwrap_ok\b/,
    /\bunwrap_err\b/,
    /\buwok\b/,
    /\buwerr\b/,
];

for (const code of overloads) {
    const name = code.split('\n')[0];
    for (const pattern of forbidden) {
        assert.doesNotMatch(code, pattern, `${name} must propagate errors without ${pattern}`);
    }
    assert.deepEqual(
        unexpectedUnreachableLines(code),
        [],
        `${name} must report allocation and cleanup failures through Result without unreachable`,
    );
}

assert.doesNotMatch(facadeSrc, /\bfn\s+/, 'sort/merge facade must not keep implementation bodies');
assert.match(
    facadeSrc,
    /pub\s+#import\s+"\.\/merge\/api"\s+as\s+\*/,
    'sort/merge facade must re-export only merge/api',
);
assert.doesNotMatch(
    facadeSrc,
    /pub\s+#import\s+"\.\/merge\/(?:buffer|range)"\s+as\s+\*/,
    'sort/merge facade must not re-export raw merge buffer/range helpers',
);

for (const relPath of [
    'stdlib/alloc/collections/vec/sort/merge/buffer.nepl',
    'stdlib/alloc/collections/vec/sort/merge/buffer.n.md',
    'stdlib/alloc/collections/vec/sort/merge/range.nepl',
    'stdlib/alloc/collections/vec/sort/merge/range.n.md',
]) {
    assert.equal(fs.existsSync(path.join(repoRoot, relPath)), false, `${relPath} must not remain as a directly importable raw merge helper`);
}

assert.match(apiSrc, /fn\s+sort_merge_buffer_get\s+<\.T:\s*Copy>/, 'merge/api must own private Copy-only scratch buffer reads');
assert.match(apiSrc, /fn\s+sort_merge_buffer_set\s+<\.T:\s*Copy>\s+%impure fn MemPtr \.T impure fn i32 impure fn \.T unit/, 'merge/api must own private Copy-only scratch buffer writes');
assert.match(apiSrc, /fn\s+sort_merge_range_data\s+<\.T:\s*Ord&Copy>/, 'merge/api must own private Copy-only merge range traversal');
for (const name of ['sort_merge_buffer_get', 'sort_merge_buffer_set', 'sort_merge_range_data']) {
    assert.doesNotMatch(apiSrc, new RegExp(`pub\\s+fn\\s+${name}\\b`), `${name} must not be public`);
}
assert.doesNotMatch(apiSrc, /#import\s+"\.\/(?:buffer|range)"\s+as\s+\*/, 'merge/api must not depend on directly importable raw merge helper modules');

console.log('sort merge unsafe unwrap regression passed');

function sourceWithoutComments(file) {
    return stripNeplComments(fs.readFileSync(path.join(repoRoot, file), 'utf8'));
}

function unexpectedUnreachableLines(code) {
    const functionLines = code.split(/\r?\n/);
    const unexpected = [];
    for (let i = 0; i < functionLines.length; i += 1) {
        if (!/#intrinsic\s+"unreachable"/.test(functionLines[i])) continue;
        unexpected.push(`${i + 1}: ${functionLines[i].trim()}`);
    }
    return unexpected;
}

#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { legacyTypeSyntaxView } = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const rootRelPath = 'stdlib/alloc/string.nepl';
const accessRelPath = 'stdlib/alloc/string/access.nepl';
const byteIndexRelPath = 'stdlib/alloc/string/byte_index.nepl';
const rootSrc = fs.readFileSync(path.join(repoRoot, rootRelPath), 'utf8');
const accessSrc = fs.readFileSync(path.join(repoRoot, accessRelPath), 'utf8');
const byteIndexSrc = fs.readFileSync(path.join(repoRoot, byteIndexRelPath), 'utf8');
const rootCode = legacyTypeSyntaxView(rootSrc);
const accessCode = legacyTypeSyntaxView(accessSrc);
const byteIndexCode = byteIndexSrc.replace(/^\s*\/\/.*$/gm, '');

function neplFunctionBody(src, name) {
    const re = new RegExp(`(?:pub\\s+)?fn\\s+${name}\\b[\\s\\S]*?(?=\\n(?:pub\\s+)?fn\\s+|\\nstruct\\s+|\\n#|$)`);
    const match = src.match(re);
    assert.ok(match, `${name} must be defined`);
    return match[0];
}

assert.match(rootSrc, /pub #import "\.\/string\/access" as \*/, 'alloc/string facade must re-export string/access');
assert.doesNotMatch(rootSrc, /pub #import "\.\/string\/byte_index" as \*/, 'alloc/string facade must not re-export raw string byte-index helpers');
assert.doesNotMatch(accessSrc, /#import "alloc\/string\/storage" as \*/, 'string/access must not depend on public storage raw-address helpers');
assert.match(accessCode, /\bfn\s+string_access_addr\b/, 'string/access must keep str raw-address projection private to the access module');
assert.doesNotMatch(accessCode, /\bpub\s+fn\s+string_access_addr\b/, 'string_access_addr must not be public');

for (const name of [
    'len',
    'str_byte_len',
    'byte_at',
]) {
    assert.doesNotMatch(rootCode, new RegExp(`fn\\s+${name}\\b`), `${rootRelPath} must not own ${name}`);
    assert.match(accessCode, new RegExp(`fn\\s+${name}\\b`), `${accessRelPath} must own ${name}`);
}

assert.doesNotMatch(accessCode, /\bpub\s+fn\s+string_byte_at_unchecked\b/, 'string/access must not expose unchecked byte access');
assert.doesNotMatch(byteIndexCode, /\bpub\s+fn\s+string_byte_at_unchecked\b/, 'string/byte_index must not expose unchecked byte access');
assert.match(byteIndexCode, /\bstruct\s+StringByteIndex\b/, 'string/byte_index must define the checked byte-index witness');
assert.doesNotMatch(byteIndexCode, /\bpub\s+struct\s+StringByteIndex\b/, 'StringByteIndex constructor must stay private');
assert.match(byteIndexCode, /\bpub\s+fn\s+checked_string_byte_index\s+%fn\s+str\s+fn\s+i32\s+Option\s+StringByteIndex\b/, 'the checked constructor must accept a string and a byte offset');
assert.match(byteIndexCode, /\bpub\s+fn\s+string_byte_at_checked\s+%fn\s+StringByteIndex\s+i32\s+\\\w+\s*:/, 'the reader must take only the checked position, with no second string');
assert.match(byteIndexCode, /\bfn\s+string_byte_access_addr\b/, 'string/byte_index must keep raw address projection private');
assert.doesNotMatch(byteIndexCode, /\bpub\s+fn\s+string_byte_access_addr\b/, 'string_byte_access_addr must not be public');
assert.match(
    accessCode,
    /fn\s+byte_at[\s\S]*lt\s+idx\s+0[\s\S]*le\s+n\s+idx[\s\S]*string_byte_at_checked_raw\s+s\s+idx/,
    'byte_at must bounds-check before delegating to private raw byte access',
);
assert.doesNotMatch(
    neplFunctionBody(byteIndexCode, 'checked_string_byte_at'),
    /\bload_u8\b|\bstring_byte_access_addr\b|#intrinsic\s+"unreachable"/,
    'a single checked read must not bypass bounds checks through raw access',
);
assert.doesNotMatch(
    byteIndexCode,
    /\bpub\s+fn\s+string_byte_or_invalid\b/,
    'the private sentinel helper must not become public API',
);
assert.doesNotMatch(
    byteIndexCode,
    /\bstring_byte_at_checked_or_unreachable\b|#intrinsic\s+"unreachable"/,
    'string/byte_index must not keep the transitional trap helper',
);
const stringByteEqBody = neplFunctionBody(byteIndexCode, 'string_byte_eq');
assert.doesNotMatch(
    stringByteEqBody,
    /\bload_u8\b|\bstring_byte_access_addr\b|#intrinsic\s+"unreachable"/,
    'string_byte_eq must not perform raw byte access or trap directly',
);
assert.match(
    stringByteEqBody,
    /\bexpected\b/,
    'string_byte_eq must compare against the expected byte value',
);
const stringByteAsciiSpaceBody = neplFunctionBody(byteIndexCode, 'string_byte_is_ascii_space');
assert.doesNotMatch(
    stringByteAsciiSpaceBody,
    /\bload_u8\b|\bstring_byte_access_addr\b|#intrinsic\s+"unreachable"/,
    'string_byte_is_ascii_space must not perform raw byte access or trap directly',
);
assert.match(
    stringByteAsciiSpaceBody,
    /' '[\s\S]*'\\t'[\s\S]*'\\n'[\s\S]*'\\r'/,
    'string_byte_is_ascii_space must cover the documented ASCII whitespace bytes',
);
assert.match(
    byteIndexCode,
    /fn\s+string_bytes_eq[\s\S]*match\s+checked_string_byte_at\s+a\s+a_idx:[\s\S]*match\s+checked_string_byte_at\s+b\s+b_idx:[\s\S]*eq\s+ba\s+bb/,
    'string_bytes_eq must require checked byte evidence for both strings',
);
assert.match(
    byteIndexCode,
    /fn\s+string_bytes_cmp[\s\S]*Option\s+i32[\s\S]*match\s+checked_string_byte_at\s+a\s+a_idx:[\s\S]*match\s+checked_string_byte_at\s+b\s+b_idx:[\s\S]*some\s+-1[\s\S]*some\s+1[\s\S]*some\s+0/,
    'string_bytes_cmp must expose byte ordering only after checked evidence for both strings',
);

console.log('alloc/string access boundary regression passed');

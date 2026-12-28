#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { stripNeplComments } = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const rootRelPath = 'stdlib/alloc/string.nepl';
const accessRelPath = 'stdlib/core/str.nepl';
const byteIndexRelPath = 'stdlib/alloc/string/byte_index.nepl';
const rootSrc = fs.readFileSync(path.join(repoRoot, rootRelPath), 'utf8');
const accessSrc = fs.readFileSync(path.join(repoRoot, accessRelPath), 'utf8');
const byteIndexSrc = fs.readFileSync(path.join(repoRoot, byteIndexRelPath), 'utf8');
const rootCode = stripNeplComments(rootSrc);
const accessCode = stripNeplComments(accessSrc);
const byteIndexCode = stripNeplComments(byteIndexSrc);

function neplFunctionBody(src, name) {
    const re = new RegExp(`(?:pub\\s+)?fn\\s+${name}\\b[\\s\\S]*?(?=\\n(?:pub\\s+)?fn\\s+|\\nstruct\\s+|\\n#|$)`);
    const match = src.match(re);
    assert.ok(match, `${name} must be defined`);
    return match[0];
}

assert.match(rootSrc, /pub #import "core\/str" as \*/, 'alloc/string facade must re-export core/str');
assert.doesNotMatch(rootSrc, /pub #import "\.\/string\/byte_index" as \*/, 'alloc/string facade must not re-export raw string byte-index helpers');
assert.doesNotMatch(accessCode, /#import\s+"(?:alloc|platforms|std)\//, 'core/str must not depend on a higher layer');
assert.match(accessCode, /\bfn\s+address\b/, 'core/str must keep str raw-address projection private to the access module');
assert.doesNotMatch(accessCode, /\bpub\s+fn\s+address\b/, 'address must not be public');

for (const name of [
    'len',
    'byte_at',
    'byte_at_or',
]) {
    assert.doesNotMatch(rootCode, new RegExp(`fn\\s+${name}\\b`), `${rootRelPath} must not own ${name}`);
    assert.match(accessCode, new RegExp(`fn\\s+${name}\\b`), `${accessRelPath} must own ${name}`);
}

assert.doesNotMatch(accessCode, /\bpub\s+fn\s+string_byte_at_unchecked\b/, 'core/str must not expose unchecked byte access');
assert.doesNotMatch(byteIndexCode, /\bpub\s+fn\s+string_byte_at_unchecked\b/, 'string/byte_index must not expose unchecked byte access');
assert.match(byteIndexCode, /\bstruct\s+StringByteIndex\b/, 'string/byte_index must define the checked byte-index witness');
assert.doesNotMatch(byteIndexCode, /\bpub\s+struct\s+StringByteIndex\b/, 'StringByteIndex constructor must stay private');
assert.match(byteIndexCode, /\bpub\s+fn\s+checked_string_byte_index\s+%fn\s+str\s+fn\s+i32\s+Option\s+StringByteIndex\b/, 'the checked constructor must accept a string and a byte offset');
assert.match(byteIndexCode, /\bpub\s+fn\s+string_byte_at_checked\s+%fn\s+StringByteIndex\s+i32\s+\\\w+\s*:/, 'the reader must take only the checked position, with no second string');
assert.match(byteIndexCode, /\bfn\s+string_byte_access_addr\b/, 'string/byte_index must keep raw address projection private');
assert.doesNotMatch(byteIndexCode, /\bpub\s+fn\s+string_byte_access_addr\b/, 'string_byte_access_addr must not be public');
const optionalRead = neplFunctionBody(byteIndexCode, 'checked_string_byte_at');
assert.match(
    optionalRead,
    /pub\s+fn\s+checked_string_byte_at\s+%fn\s+str\s+fn\s+i32\s+Option\s+i32\s+\\s\\idx:\s+string::byte_at\s+s\s+idx\s*$/,
    'the existing public optional read must preserve its signature and delegate to core/str',
);
assert.doesNotMatch(
    optionalRead,
    /\bload(?:_u8)?\b|\bstring_byte_access_addr\b|#intrinsic\s+"unreachable"/,
    'a single checked read must not bypass bounds checks through raw access',
);
assert.doesNotMatch(
    byteIndexCode,
    /\bstring_byte_or_invalid\b/,
    'the private sentinel helper must not duplicate core/str byte_at_or',
);
assert.doesNotMatch(
    byteIndexCode,
    /\bstring_byte_at_checked_or_unreachable\b|#intrinsic\s+"unreachable"/,
    'string/byte_index must not keep the transitional trap helper',
);
const stringByteEqBody = neplFunctionBody(byteIndexCode, 'string_byte_eq');
assert.doesNotMatch(
    stringByteEqBody,
    /\bload(?:_u8)?\b|\bstring_byte_access_addr\b|#intrinsic\s+"unreachable"/,
    'string_byte_eq must not perform raw byte access or trap directly',
);
assert.match(
    stringByteEqBody,
    /let\s+actual\s+%i32\s+string::byte_at_or\s+s\s+idx\s+-1\s+and\s+ne\s+actual\s+-1\s+eq\s+actual\s+expected\b/,
    'string_byte_eq must reject missing bytes even when the expected value is -1',
);
const stringByteAsciiSpaceBody = neplFunctionBody(byteIndexCode, 'string_byte_is_ascii_space');
assert.doesNotMatch(
    stringByteAsciiSpaceBody,
    /\bload(?:_u8)?\b|\bstring_byte_access_addr\b|#intrinsic\s+"unreachable"/,
    'string_byte_is_ascii_space must not perform raw byte access or trap directly',
);
assert.match(
    stringByteAsciiSpaceBody,
    /pub\s+fn\s+string_byte_is_ascii_space\s+%fn\s+str\s+fn\s+i32\s+bool\s+\\s\\idx:\s+string::is_ascii_space_at\s+s\s+idx\s*$/,
    'the compatibility predicate must delegate to the same core/str whitespace check',
);
assert.match(
    neplFunctionBody(accessCode, 'is_ascii_space_at'),
    /\bis_ascii_space\s+byte_at_or\s+s\s+idx\s+-1\s*$/,
    'ASCII space detection must use a checked read with an out-of-range fallback',
);
assert.match(
    neplFunctionBody(accessCode, 'is_ascii_space'),
    /' '[\s\S]*'\\t'[\s\S]*'\\n'[\s\S]*'\\r'[\s\S]*_:\s+false\b/,
    'the core predicate must recognize the four documented whitespace bytes and reject the fallback',
);
assert.match(
    neplFunctionBody(byteIndexCode, 'string_bytes_eq'),
    /fn\s+string_bytes_eq[\s\S]*match\s+string::byte_at\s+a\s+a_idx:[\s\S]*match\s+string::byte_at\s+b\s+b_idx:[\s\S]*eq\s+ba\s+bb/,
    'string_bytes_eq must require checked byte evidence for both strings',
);
assert.match(
    neplFunctionBody(byteIndexCode, 'string_bytes_cmp'),
    /fn\s+string_bytes_cmp[\s\S]*Option\s+i32[\s\S]*match\s+string::byte_at\s+a\s+a_idx:[\s\S]*match\s+string::byte_at\s+b\s+b_idx:[\s\S]*some\s+-1[\s\S]*some\s+1[\s\S]*some\s+0/,
    'string_bytes_cmp must expose byte ordering only after checked evidence for both strings',
);

const widthCode = stripNeplComments(fs.readFileSync(path.join(repoRoot, 'stdlib/platforms/wasix/tui/text/width.nepl'), 'utf8'));
assert.doesNotMatch(widthCode, /#import\s+"(?:alloc|std|platforms)\//, 'TUI width scanning must use only core dependencies');
assert.match(
    neplFunctionBody(widthCode, 'str_byte_at'),
    /pub\s+fn\s+str_byte_at\s+%impure\s+fn\s+str\s+impure\s+fn\s+i32\s+i32\s+\\s\\i:\s+byte_at_or\s+s\s+i\s+-1\s*$/,
    'the TUI compatibility function must preserve its effect and its -1 fallback',
);
for (const [file, name] of [
    ['stdlib/alloc/string/char_offsets.nepl', 'str_utf8_step_width_at'],
    ['stdlib/alloc/string/slice/char.nepl', 'str_next_char_result'],
]) {
    const code = stripNeplComments(fs.readFileSync(path.join(repoRoot, file), 'utf8'));
    assert.doesNotMatch(code, /#import\s+"alloc\/string\/byte_index"/, file + ' must not import the byte-index witness API');
    const body = neplFunctionBody(code, name);
    assert.match(body, /\bbyte_at_or\s+s\s+byte_index\s+-1\b/, name + ' must check the leading byte');
    assert.match(body, /\bbyte_at_or\s+s\s+add\s+byte_index\s+3\s+-1\b/, name + ' must check the final byte of a four-byte scalar');
    assert.doesNotMatch(body, /\b(?:load_u8|checked_string_byte_at)\b/, name + ' must use core/str for byte reads');
}

console.log('alloc/string access boundary regression passed');

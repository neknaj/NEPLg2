#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { legacyTypeSyntaxView } = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');

function read(relPath) {
    return fs.readFileSync(path.join(repoRoot, relPath), 'utf8');
}

function codeOnly(src) {
    return legacyTypeSyntaxView(src);
}

const rootRelPath = 'stdlib/std/text.nepl';
const validateRelPath = 'stdlib/std/text/validate.nepl';
const decodeRelPath = 'stdlib/std/text/decode.nepl';

const rootCode = codeOnly(read(rootRelPath));
const validateCode = codeOnly(read(validateRelPath));
const decodeCode = codeOnly(read(decodeRelPath));

assert.doesNotMatch(rootCode, /pub\s+#import\s+"\.\/text\/validate"\s+as\s+@merge/, 'std/text facade must not re-export raw validation helpers');
assert.doesNotMatch(rootCode, /pub\s+#import\s+"\.\/text\/decode"\s+as\s+@merge/, 'std/text facade must not re-export raw decode helpers');
assert.match(rootCode, /pub\s+#import\s+"alloc\/io\/bytebuf"\s+as\s+\{\s*from_utf8\s*\}/, 'std/text must expose both checked conversion overloads');
assert.match(read(rootRelPath), /`std\/text\/validate`.*`std\/text\/decode`/, 'std/text must document where to access raw helpers');

assert.doesNotMatch(rootCode, /\bfn\s+/, 'std/text facade must not keep implementation functions');
assert.doesNotMatch(rootCode, /\benum\s+/, 'std/text facade must not keep UTF-8 classifier enums');

for (const helper of [
    'TextUtf8LeadKind',
    'text_utf8_in_range',
    'text_utf8_is_continuation',
    'text_utf8_lead_kind',
    'text_utf8_byte_at_checked',
    'text_utf8_validate_mem',
]) {
    assert.match(validateCode, new RegExp(`\\b${helper}\\b`), `${helper} must stay in std/text/validate`);
    assert.doesNotMatch(decodeCode, new RegExp(`\\b(?:enum|fn)\\s+${helper}\\b`), `${helper} must not be defined in std/text/decode`);
}

assert.doesNotMatch(
    validateCode,
    /\bpub\s+fn\s+text_utf8_validate_(?:two|three|four)\b/,
    'std/text sequence validators must stay private implementation details',
);
assert.doesNotMatch(
    validateCode,
    /\bfn\s+text_utf8_byte_at\b/,
    'std/text must not expose the old unchecked byte reader name',
);
assert.match(
    validateCode,
    /\bfn\s+text_utf8_lead_kind\b[\s\S]*and\s+ge\s+b\s+0\s+le\s+b\s+127/,
    'std/text UTF-8 classifier must not classify negative sentinel bytes as ASCII',
);
assert.match(
    validateCode,
    /\bfn\s+text_utf8_byte_at_checked\b[\s\S]*or\s+lt\s+idx\s+0\s+le\s+byte_len\s+idx[\s\S]*let\s+ptr\s+<MemPtr<u8>>\s+mem_ptr_add\s+data\s+idx[\s\S]*match\s+load_u8\s+ptr:/,
    'std/text checked byte reader must carry byte_len and keep mem_ptr_add as call-head evidence',
);
assert.match(
    decodeCode,
    /\btext_utf8_byte_at_checked\s+data\s+byte_len\s+i\b/,
    'std/text decode must use the byte_len-carrying checked reader for the leading byte',
);

for (const helper of [
    'text_is_valid_scalar',
    'text_utf8_decode_next',
    'text_utf8_encode_char',
]) {
    assert.match(decodeCode, new RegExp(`\\bfn\\s+${helper}\\b`), `${helper} must stay in std/text/decode`);
    assert.doesNotMatch(validateCode, new RegExp(`\\bfn\\s+${helper}\\b`), `${helper} must not be defined in std/text/validate`);
}

assert.doesNotMatch(
    validateCode,
    /\bfn\s+from_utf8\b/,
    'std/text/validate must not own ByteBuf-to-str conversion',
);
assert.doesNotMatch(
    decodeCode,
    /\bfn\s+from_utf8\b/,
    'std/text/decode must not own ByteBuf-to-str conversion',
);

assert.match(
    decodeCode,
    /#import\s+"\.\/validate"\s+as\s+\*/,
    'std/text/decode must reuse UTF-8 validation helpers from std/text/validate',
);
console.log('stdlib text boundary regression passed');

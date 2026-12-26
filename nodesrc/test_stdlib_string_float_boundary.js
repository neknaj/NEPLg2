#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { legacyTypeSyntaxView } = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const rootRelPath = 'stdlib/alloc/string.nepl';
const floatRelPath = 'stdlib/alloc/string/float.nepl';
const formatRelPath = 'stdlib/alloc/string/float/format.nepl';
const parseRelPath = 'stdlib/alloc/string/float/parse.nepl';
const rootSrc = fs.readFileSync(path.join(repoRoot, rootRelPath), 'utf8');
const floatSrc = fs.readFileSync(path.join(repoRoot, floatRelPath), 'utf8');
const formatSrc = fs.readFileSync(path.join(repoRoot, formatRelPath), 'utf8');
const parseSrc = fs.readFileSync(path.join(repoRoot, parseRelPath), 'utf8');
const rootCode = legacyTypeSyntaxView(rootSrc);
const floatCode = legacyTypeSyntaxView(floatSrc);
const formatCode = legacyTypeSyntaxView(formatSrc);
const parseCode = legacyTypeSyntaxView(parseSrc);

assert.match(rootSrc, /pub #import "\.\/string\/float" as \*/, 'alloc/string facade must re-export string/float');
assert.match(floatSrc, /pub #import "\.\/float\/format" as \*/, 'alloc/string/float facade must re-export float/format');
assert.match(floatSrc, /pub #import "\.\/float\/parse" as \*/, 'alloc/string/float facade must re-export float/parse');

for (const importPath of [
    'core/mem',
    'core/str',
    'alloc/string/integer/format',
    'alloc/string/storage',
]) {
    assert.match(formatSrc, new RegExp(`#import "${importPath}" as \\*`), `string/float/format must import ${importPath} directly`);
}

for (const importPath of [
    'core/str',
]) {
    assert.match(parseSrc, new RegExp(`#import "${importPath}" as \\*`), `string/float/parse must import ${importPath} directly`);
}

for (const name of [
    'from_f64_fraction_trim_len',
    'from_f64_write_fraction_digits_result',
    'from_f64_build_fixed_result',
    'from_f64_result',
    'from_f64',
    'from_f32',
]) {
    assert.doesNotMatch(rootCode, new RegExp(`fn\\s+${name}\\b`), `${rootRelPath} must not own ${name}`);
    assert.doesNotMatch(floatCode, new RegExp(`fn\\s+${name}\\b`), `${floatRelPath} facade must not own ${name}`);
    assert.match(formatCode, new RegExp(`fn\\s+${name}\\b`), `${formatRelPath} must own ${name}`);
    assert.doesNotMatch(parseCode, new RegExp(`fn\\s+${name}\\b`), `${parseRelPath} must not own format API ${name}`);
}

for (const name of [
    'to_f64',
    'to_f32',
]) {
    assert.doesNotMatch(rootCode, new RegExp(`fn\\s+${name}\\b`), `${rootRelPath} must not own ${name}`);
    assert.doesNotMatch(floatCode, new RegExp(`fn\\s+${name}\\b`), `${floatRelPath} facade must not own ${name}`);
    assert.doesNotMatch(formatCode, new RegExp(`fn\\s+${name}\\b`), `${formatRelPath} must not own parse API ${name}`);
    assert.match(parseCode, new RegExp(`fn\\s+${name}\\b`), `${parseRelPath} must own ${name}`);
}

assert.match(
    formatCode,
    /fn\s+from_f64_build_fixed_result[\s\S]*string_alloc_region[\s\S]*mem_copy[\s\S]*from_f64_write_fraction_digits_result[\s\S]*string_finish/,
    'f64 formatting must build owned output through one fixed-size string storage allocation',
);
assert.doesNotMatch(
    formatCode,
    /\bstring_builder_with_capacity_result\b|\bsb_append_result\b|\bsb_build_result\b/,
    'f64 formatting must not reintroduce growable StringBuilder owner chains',
);
assert.doesNotMatch(
    formatCode,
    /\b(?:scratch_raw|alloc_ptr<u8>\s+6|string_from_mem_unchecked_result)\b/,
    'string/float must not reintroduce raw scratch formatting',
);
assert.match(
    parseCode,
    /fn\s+decimal_value[\s\S]*let\s+mut\s+has_digit\s+false[\s\S]*set\s+has_digit\s+true[\s\S]*if\s+has_digit:[\s\S]*decimal_exponent[\s\S]*else:\s*Result::Err\s+1/,
    'floating-point parsing must require a digit in the significand before accepting an exponent',
);
assert.match(
    parseCode,
    /fn\s+decimal_value[\s\S]*lt\s+i\s+0[\s\S]*le\s+n\s+i[\s\S]*gt\s+n\s+len\s+s[\s\S]*byte_at_or\s+s\s+i\s+-1/,
    'float parsing must bound the nonempty source interval and read each byte through core/str',
);
assert.match(
    parseCode,
    /fn\s+decimal_exponent[\s\S]*lt\s+i\s+end[\s\S]*byte_at_or\s+source\s+i\s+-1[\s\S]*gt\s+digit\s+9[\s\S]*set\s+valid\s+false/,
    'the exponent must contain a digit, and invalid suffixes must fail even after saturation',
);
assert.doesNotMatch(parseCode, /\b(?:load_u8|string_byte_at_unchecked)\b/);

assert.match(
    parseSrc,
    /整数部と小数部を合わせて少なくとも 1 桁の digit が必要です[\s\S]*末尾に未消費 byte が残る入力は `Result::Err` とします[\s\S]*`nan` \/ `inf` などの記号名は `Result::Err` とします/,
    'float parser docs must pin digit, clean end-of-input, and symbolic-value rejection contracts',
);
assert.match(
    parseSrc,
    /ISS-20260606T052400000Z-STRING-FLOAT-PARSE-ERROR-KIND-COLLAPSED-I32-4B21D9A7[\s\S]*ISS-20260606T053000000Z-STRING-FLOAT-PARSE-SPECIAL-VALUE-POLICY-MISSING-7C18B2D4/,
    'float parser docs must track typed error and special-value policy debt as issues',
);
assert.match(formatCode, /\b(?:mem_ptr_addr|store_u8|mem_copy|RegionToken)\b/, 'string/float/format must carry source-level raw memory evidence');
assert.doesNotMatch(floatCode, /\b(?:mem_ptr_addr|store_u8|load_u8|mem_copy|RegionToken)\b/, 'string/float facade must not carry direct raw memory evidence');

console.log('alloc/string float boundary regression passed');

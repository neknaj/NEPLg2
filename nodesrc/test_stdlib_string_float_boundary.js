#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { stripNeplComments } = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const rootRelPath = 'stdlib/alloc/string.nepl';
const floatRelPath = 'stdlib/alloc/string/float.nepl';
const formatRelPath = 'stdlib/alloc/string/float/format.nepl';
const parseRelPath = 'stdlib/core/str/float/parse.nepl';
const rootSrc = fs.readFileSync(path.join(repoRoot, rootRelPath), 'utf8');
const floatSrc = fs.readFileSync(path.join(repoRoot, floatRelPath), 'utf8');
const formatSrc = fs.readFileSync(path.join(repoRoot, formatRelPath), 'utf8');
const parseSrc = fs.readFileSync(path.join(repoRoot, parseRelPath), 'utf8');
const rootCode = stripNeplComments(rootSrc);
const floatCode = stripNeplComments(floatSrc);
const formatCode = stripNeplComments(formatSrc);
const parseCode = stripNeplComments(parseSrc);

assert.match(rootSrc, /pub #import "\.\/string\/float" as \*/, 'alloc/string facade must re-export string/float');
assert.match(floatSrc, /pub #import "\.\/float\/format" as \*/, 'alloc/string/float facade must re-export float/format');
assert.match(floatSrc, /pub #import "core\/str\/float\/parse" as \*/, 'alloc/string/float facade must re-export float/parse');

for (const importPath of [
    'core/mem',
    'core/str',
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
    'fraction_length',
    'write_fraction',
    'format_fixed',
    'try_format',
    'format',
]) {
    assert.doesNotMatch(rootCode, new RegExp(`fn\\s+${name}\\b`), `${rootRelPath} must not own ${name}`);
    assert.doesNotMatch(floatCode, new RegExp(`fn\\s+${name}\\b`), `${floatRelPath} facade must not own ${name}`);
    assert.match(formatCode, new RegExp(`fn\\s+${name}\\b`), `${formatRelPath} must own ${name}`);
    assert.doesNotMatch(parseCode, new RegExp(`fn\\s+${name}\\b`), `${parseRelPath} must not own format API ${name}`);
}

assert.doesNotMatch(formatCode, /alloc\/string\/integer\/format|\bformat_radix\b/, 'a temporary string for the whole part would retain an extra allocation');
assert.match(formatCode, /fn\s+format_finite[\s\S]*string_alloc_region[\s\S]*emit_whole[\s\S]*emit_fraction[\s\S]*string_finish/, 'write both parts into the same allocation');
assert.match(formatCode, /fn\s+checked_fraction[\s\S]*le_u\s+d0\s+9[\s\S]*le_u\s+d5\s+9/);

for (const type of ['f32', 'f64']) {
    assert.match(formatCode, new RegExp(`^pub fn format %fn ${type} str `, 'm'));
    assert.match(formatCode, new RegExp(`^pub fn try_format %fn ${type} Result str StdErrorKind `, 'm'));
    for (const input of ['str', 'NumberText']) {
        const signature = `pub fn parse %fn ${input} Result ${type} FloatParseError`;
        assert.match(parseCode, new RegExp(`^${signature} `, 'm'));
    }
}

for (const [file, code] of [[rootRelPath, rootCode], [floatRelPath, floatCode], [formatRelPath, formatCode]]) {
    assert.doesNotMatch(code, /\bfn\s+parse\b/, `${file} must not define parse`);
}
for (const code of [rootCode, floatCode, formatCode, parseCode]) {
    assert.doesNotMatch(code, /\bfn\s+to_f(?:32|64)\b/);
}
assert.doesNotMatch(parseCode, /\bResult\s+f(?:32|64)\s+i32\b|\bResult::Err\s+1\b/);

assert.match(
    formatCode,
    /fn\s+format_fixed[\s\S]*checked_fraction[\s\S]*string_alloc_region[\s\S]*mem_copy[\s\S]*emit_fraction[\s\S]*string_finish/,
    'f64 formatting must build owned output through one fixed-size string storage allocation',
);
assert.doesNotMatch(
    formatCode,
    /\bstring_builder_with_capacity_result\b|\bsb_append_result\b|\bsb_build_result\b/,
    'f64 formatting must not reintroduce growable StringBuilder owner chains',
);
assert.doesNotMatch(
    formatCode,
    /\b(?:scratch_raw|alloc_ptr\s*<u8>\s+6|string_from_mem_unchecked_result)\b/,
    'string/float must not reintroduce raw scratch formatting',
);
// 入力の範囲、仮数と指数部の桁数、エラー位置は test_stdlib_string_number.cts で実行して照合する。
assert.match(parseCode, /\bbyte_at_or\b/);
assert.doesNotMatch(parseCode, /\b(?:load(?:_u8)?|string_byte_at_unchecked)\b/);

const parseDoc = parseSrc.split(/\r?\n/).filter(line => line.startsWith('//:')).join('\n')
    .replace(/\[([^\[\]\n/]+)\/[ぁ-ゖー]+\]/gu, '$1');
assert.match(parseDoc, /仮数と指数部.*1 桁以上.*十進数字/);
assert.match(parseDoc, /末尾.*未消費.*拒否/);
assert.match(parseDoc, /`InvalidCharacter`.*`InvalidExponentDigit`/);
assert.match(parseDoc, /`MissingMantissaDigits`.*`MissingExponentDigits`/);
assert.match(parseDoc, /`nan`.*`inf`.*完全に一致.*`UnsupportedSymbol`/);
assert.match(parseDoc, /丸め.*無限大.*符号付きゼロ.*成功/);
assert.match(formatCode, /\b(?:mem_ptr_addr|store_u8|mem_copy|RegionToken)\b/, 'string/float/format must carry source-level raw memory evidence');
assert.doesNotMatch(floatCode, /\b(?:mem_ptr_addr|(?:load|store)(?:_u8)?|mem_copy|RegionToken)\b/, 'string/float facade must not carry direct raw memory evidence');

console.log('alloc/string float boundary regression passed');

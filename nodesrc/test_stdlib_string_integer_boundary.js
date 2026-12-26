#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { stripNeplComments } = require('./source_policy/stdlib_builder_owner');

const repoRoot = path.resolve(__dirname, '..');
const rootRelPath = 'stdlib/alloc/string.nepl';
const integerRelPath = 'stdlib/alloc/string/integer.nepl';
const commonRelPath = 'stdlib/alloc/string/integer/common.nepl';
const commonBoolRelPath = 'stdlib/alloc/string/integer/common/bool.nepl';
const commonRadixRelPath = 'stdlib/alloc/string/integer/common/radix.nepl';
const commonU128RelPath = 'stdlib/alloc/string/integer/common/u128.nepl';
const formatRelPath = 'stdlib/alloc/string/integer/format.nepl';
const parseRelPath = 'stdlib/alloc/string/integer/parse.nepl';
const rootSrc = fs.readFileSync(path.join(repoRoot, rootRelPath), 'utf8');
const integerSrc = fs.readFileSync(path.join(repoRoot, integerRelPath), 'utf8');
const commonSrc = fs.readFileSync(path.join(repoRoot, commonRelPath), 'utf8');
const commonBoolSrc = fs.readFileSync(path.join(repoRoot, commonBoolRelPath), 'utf8');
const commonRadixSrc = fs.readFileSync(path.join(repoRoot, commonRadixRelPath), 'utf8');
const commonU128Src = fs.readFileSync(path.join(repoRoot, commonU128RelPath), 'utf8');
const formatSrc = fs.readFileSync(path.join(repoRoot, formatRelPath), 'utf8');
const parseSrc = fs.readFileSync(path.join(repoRoot, parseRelPath), 'utf8');
const rootCode = stripNeplComments(rootSrc);
const integerCode = stripNeplComments(integerSrc);
const commonCode = stripNeplComments(commonSrc);
const commonBoolCode = stripNeplComments(commonBoolSrc);
const commonRadixCode = stripNeplComments(commonRadixSrc);
const commonU128Code = stripNeplComments(commonU128Src);
const formatCode = stripNeplComments(formatSrc);
const parseCode = stripNeplComments(parseSrc);

assert.match(rootSrc, /pub #import "\.\/string\/integer" as \*/, 'alloc/string facade must re-export string/integer');
assert.match(integerSrc, /pub #import "\.\/integer\/common" as \*/, 'string/integer must re-export integer/common helpers');
assert.match(integerSrc, /pub #import "\.\/integer\/format" as \*/, 'string/integer must re-export integer/format APIs');
assert.match(integerSrc, /pub #import "\.\/integer\/parse" as \*/, 'string/integer must re-export integer/parse APIs');
assert.match(commonSrc, /pub #import "\.\/common\/bool" as \*/, 'string/integer/common facade must re-export bool helpers');
assert.match(commonSrc, /pub #import "\.\/common\/radix" as \*/, 'string/integer/common facade must re-export radix helpers');
assert.match(commonSrc, /pub #import "\.\/common\/u128" as \*/, 'string/integer/common facade must re-export u128 helpers');

for (const importPath of [
    'alloc/string/storage',
    'alloc/string/builder',
]) {
    assert.match(formatSrc, new RegExp(`#import "${importPath}" as \\*`), `string/integer/format must import ${importPath} directly`);
}

for (const importPath of [
    'core/str',
]) {
    assert.match(parseSrc, new RegExp(`#import "${importPath}" as \\*`), `string/integer/parse must import ${importPath} directly`);
}

for (const name of [
    'from_bool',
    'to_bool',
]) {
    assert.doesNotMatch(rootCode, new RegExp(`fn\\s+${name}\\b`), `${rootRelPath} must not own ${name}`);
    assert.doesNotMatch(integerCode, new RegExp(`fn\\s+${name}\\b`), `${integerRelPath} must not own common helper ${name}`);
    assert.doesNotMatch(commonCode, new RegExp(`fn\\s+${name}\\b`), `${commonRelPath} facade must not own common helper ${name}`);
    assert.match(commonBoolCode, new RegExp(`fn\\s+${name}\\b`), `${commonBoolRelPath} must own ${name}`);
    assert.doesNotMatch(commonRadixCode, new RegExp(`fn\\s+${name}\\b`), `${commonRadixRelPath} must not own bool helper ${name}`);
    assert.doesNotMatch(commonU128Code, new RegExp(`fn\\s+${name}\\b`), `${commonU128RelPath} must not own bool helper ${name}`);
    assert.doesNotMatch(formatCode, new RegExp(`fn\\s+${name}\\b`), `${formatRelPath} must not own common helper ${name}`);
    assert.doesNotMatch(parseCode, new RegExp(`fn\\s+${name}\\b`), `${parseRelPath} must not own common helper ${name}`);
}

for (const name of [
    'digit_to_char_lower',
    'digit_from_char',
    'digit_or',
    'validate_radix',
]) {
    assert.doesNotMatch(rootCode, new RegExp(`fn\\s+${name}\\b`), `${rootRelPath} must not own ${name}`);
    assert.doesNotMatch(integerCode, new RegExp(`fn\\s+${name}\\b`), `${integerRelPath} must not own common helper ${name}`);
    assert.doesNotMatch(commonCode, new RegExp(`fn\\s+${name}\\b`), `${commonRelPath} facade must not own common helper ${name}`);
    assert.doesNotMatch(commonBoolCode, new RegExp(`fn\\s+${name}\\b`), `${commonBoolRelPath} must not own radix helper ${name}`);
    assert.match(commonRadixCode, new RegExp(`fn\\s+${name}\\b`), `${commonRadixRelPath} must own ${name}`);
    assert.doesNotMatch(commonU128Code, new RegExp(`fn\\s+${name}\\b`), `${commonU128RelPath} must not own radix helper ${name}`);
    assert.doesNotMatch(formatCode, new RegExp(`fn\\s+${name}\\b`), `${formatRelPath} must not own common helper ${name}`);
    assert.doesNotMatch(parseCode, new RegExp(`fn\\s+${name}\\b`), `${parseRelPath} must not own common helper ${name}`);
}

for (const name of [
    'u128_zero',
    'u128_divrem_small',
    'u128_can_mul_add_small',
]) {
    assert.doesNotMatch(rootCode, new RegExp(`fn\\s+${name}\\b`), `${rootRelPath} must not own ${name}`);
    assert.doesNotMatch(integerCode, new RegExp(`fn\\s+${name}\\b`), `${integerRelPath} must not own common helper ${name}`);
    assert.doesNotMatch(commonCode, new RegExp(`fn\\s+${name}\\b`), `${commonRelPath} facade must not own common helper ${name}`);
    assert.doesNotMatch(commonBoolCode, new RegExp(`fn\\s+${name}\\b`), `${commonBoolRelPath} must not own u128 helper ${name}`);
    assert.doesNotMatch(commonRadixCode, new RegExp(`fn\\s+${name}\\b`), `${commonRadixRelPath} must not own u128 helper ${name}`);
    assert.match(commonU128Code, new RegExp(`fn\\s+${name}\\b`), `${commonU128RelPath} must own ${name}`);
    assert.doesNotMatch(formatCode, new RegExp(`fn\\s+${name}\\b`), `${formatRelPath} must not own common helper ${name}`);
    assert.doesNotMatch(parseCode, new RegExp(`fn\\s+${name}\\b`), `${parseRelPath} must not own common helper ${name}`);
}

for (const name of [
    'from_i32_radix',
    'from_u128_radix',
    'from_i128_radix',
]) {
    assert.doesNotMatch(rootCode, new RegExp(`fn\\s+${name}\\b`), `${rootRelPath} must not own ${name}`);
    assert.doesNotMatch(integerCode, new RegExp(`fn\\s+${name}\\b`), `${integerRelPath} facade must not own ${name}`);
    assert.match(formatCode, new RegExp(`fn\\s+${name}\\b`), `${formatRelPath} must own ${name}`);
    assert.doesNotMatch(parseCode, new RegExp(`fn\\s+${name}\\b`), `${parseRelPath} must not own format API ${name}`);
}

for (const name of [
    'to_i64_radix',
    'to_u128_radix',
    'to_i128_radix',
]) {
    assert.doesNotMatch(rootCode, new RegExp(`fn\\s+${name}\\b`), `${rootRelPath} must not own ${name}`);
    assert.doesNotMatch(integerCode, new RegExp(`fn\\s+${name}\\b`), `${integerRelPath} facade must not own ${name}`);
    assert.doesNotMatch(formatCode, new RegExp(`fn\\s+${name}\\b`), `${formatRelPath} must not own parse API ${name}`);
    assert.match(parseCode, new RegExp(`fn\\s+${name}\\b`), `${parseRelPath} must own ${name}`);
}

for (const name of [
    'U128DivRem',
]) {
    assert.doesNotMatch(rootCode, new RegExp(`struct\\s+${name}\\b`), `${rootRelPath} must not own ${name}`);
    assert.doesNotMatch(integerCode, new RegExp(`struct\\s+${name}\\b`), `${integerRelPath} must not own common helper struct ${name}`);
    assert.doesNotMatch(commonCode, new RegExp(`struct\\s+${name}\\b`), `${commonRelPath} facade must not own common helper struct ${name}`);
    assert.match(commonU128Code, new RegExp(`struct\\s+${name}\\b`), `${commonU128RelPath} must own ${name}`);
}

assert.doesNotMatch(
    formatCode,
    /\bconcat_result\b/,
    'string/integer/format must not depend on the alloc/string root concat facade',
);
assert.match(
    formatCode,
    /fn\s+from_i128_radix[\s\S]*string_builder_with_capacity_result[\s\S]*sb_append_byte_result[\s\S]*sb_append_result[\s\S]*sb_build_result/,
    'negative i128 formatting must prepend the sign through StringBuilder ownership APIs',
);
const integerChecks = parseCode.slice(parseCode.indexOf("pub enum IntegerParseError:"), parseCode.indexOf("fn legacy_i32 "));
assert.equal((integerChecks.match(/pub fn parse %fn (?:i32 fn )?NumberText Result i32 IntegerParseError /g) || []).length, 2);
assert.doesNotMatch(integerChecks, /Result::Err\s+1\b/, 'the typed i32 parser must preserve the cause of failure');
for (const kind of [
    "InvalidRadix", "InvalidRange", "EmptyInput", "SignWithoutDigits",
    "UnexpectedPrefix", "InvalidDigit", "PositiveOverflow", "NegativeOverflow",
]) {
    assert.ok(integerChecks.includes("IntegerParseError::" + kind), "the parser must report " + kind);
}
assert.match(
    integerChecks,
    /match validate_radix radix:[\s\S]*is_char_boundary digits\.source digits\.start[\s\S]*is_char_boundary digits\.source digits\.end[\s\S]*parse_integer_digits radix digits/,
    'the i32 parser must validate the radix and both UTF-8 boundaries before reading a digit',
);
assert.match(
    integerChecks,
    /fn\s+parse_integer_digits\b[\s\S]*digit_or\s+\(byte_at_or\s+digits\.source\s+i\s+-1\)\s+-1[\s\S]*ge\s+digit\s+0\s+lt\s+digit\s+radix/,
    'the i32 parser must reject out-of-range bytes, invalid digits and digits outside the radix',
);
assert.match(
    integerChecks,
    /fn\s+parse_integer_digits\b[\s\S]*div_s\s+bound\s+radix[\s\S]*rem_s\s+bound\s+radix[\s\S]*le\s+digit\s+remainder[\s\S]*set\s+value\s+sub\s+\(mul\s+value\s+radix\)\s+digit/,
    'the i32 parser must check the bounds before multiplying and subtracting each digit',
);
assert.match(parseSrc, /fn legacy_i32 [\s\S]*Result::Err _:\s*Result::Err 1/);
assert.equal((parseSrc.match(/^\s*legacy_i32 parse /gm) || []).length, 3, 'only the three compatibility entry points erase error details');
assert.match(
    parseCode,
    /fn\s+to_u128_radix[\s\S]*u128_can_mul_add_small/,
    'u128 parsing must keep overflow checks before multiply-add',
);
assert.match(
    parseCode,
    /fn\s+parse_u128_radix_digits_from[\s\S]*u128_can_mul_add_small[\s\S]*u128_add_small[\s\S]*u128_mul_small/,
    'shared u128 digit parsing must check overflow before multiply-add',
);
assert.doesNotMatch(
    parseCode,
    /fn\s+to_i128_radix[\s\S]*str_slice/,
    'i128 parsing must avoid allocating a signed-body slice before digit parsing',
);
assert.doesNotMatch(commonCode, /\b(?:fn|struct|enum)\s+/, `${commonRelPath} must stay as a small common facade`);
assert.match(formatCode, /\b(?:mem_ptr_addr|store_u8|RegionToken)\b/, 'string/integer/format must carry source-level raw memory evidence');
assert.doesNotMatch(integerCode, /\b(?:mem_ptr_addr|store_u8|load_u8|mem_copy|RegionToken)\b/, 'string/integer facade must not carry direct raw memory evidence');

console.log('alloc/string integer boundary regression passed');

#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { stripNeplComments } = require('./source_policy/stdlib_builder_owner');

const repoRoot = path.resolve(__dirname, '..');
const rootRelPath = 'stdlib/alloc/string.nepl';
const integerRelPath = 'stdlib/alloc/string/integer.nepl';
const commonRelPath = 'stdlib/core/str/integer/common.nepl';
const commonBoolRelPath = 'stdlib/core/str/integer/common/bool.nepl';
const commonRadixRelPath = 'stdlib/core/str/integer/common/radix.nepl';
const commonU128RelPath = 'stdlib/core/str/integer/common/u128.nepl';
const formatRelPath = 'stdlib/alloc/string/integer/format.nepl';
const parseRelPath = 'stdlib/core/str/integer/parse.nepl';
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
assert.match(integerSrc, /pub #import "core\/str\/integer\/common" as \*/, 'string/integer must re-export integer/common helpers');
assert.match(integerSrc, /pub #import "\.\/integer\/format" as \*/, 'string/integer must re-export integer/format APIs');
assert.match(integerSrc, /pub #import "core\/str\/integer\/parse" as \*/, 'string/integer must re-export integer/parse APIs');
assert.match(commonSrc, /pub #import "\.\/common\/bool" as \*/, 'string/integer/common facade must re-export bool helpers');
assert.match(commonSrc, /pub #import "\.\/common\/radix" as \*/, 'string/integer/common facade must re-export radix helpers');
assert.match(commonSrc, /pub #import "\.\/common\/u128" as \*/, 'string/integer/common facade must re-export u128 helpers');

for (const importPath of [
    'core/str/integer/common',
    'alloc/string/storage',
]) {
    assert.match(formatSrc, new RegExp(`#import "${importPath}" as \\*`), `string/integer/format must import ${importPath} directly`);
}

for (const importPath of [
    'core/str',
]) {
    assert.match(parseSrc, new RegExp(`#import "${importPath}" as \\*`), `string/integer/parse must import ${importPath} directly`);
}

for (const pattern of [/^pub fn format %fn bool str /m, /^pub fn to_bool %fn str Result bool i32 /m]) {
    assert.match(commonBoolSrc, pattern, `${commonBoolRelPath} must own the bool conversion`);
    for (const source of [rootSrc, integerSrc, commonSrc, commonRadixSrc, commonU128Src, formatSrc, parseSrc]) {
        assert.doesNotMatch(source, pattern);
    }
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

for (const type of ['i32', 'i64', 'u8', 'i128', 'u128']) {
    const decimal = new RegExp(`^pub fn format %fn ${type} str `, 'm');
    const radix = new RegExp(`^pub fn format_radix %fn ${type} fn i32 Result str IntegerFormatError `, 'm');
    for (const pattern of [decimal, radix]) {
        assert.match(formatSrc, pattern);
        for (const source of [rootSrc, integerSrc, commonSrc, commonBoolSrc, commonRadixSrc, commonU128Src, parseSrc]) {
            assert.doesNotMatch(source, pattern);
        }
    }
}
assert.doesNotMatch(formatCode, /\bfrom_(?:i32|i64|u128|i128)(?:_radix)?\b/);
assert.match(formatCode, /enum IntegerFormatError:[\s\S]*InvalidRadix\s+%?i32[\s\S]*OutOfMemory/);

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
assert.doesNotMatch(formatCode, /\b(?:string_builder_with_capacity_result|sb_append_result|sb_build_result)\b/);
assert.equal((formatCode.match(/\bstring_alloc_region\b/g) || []).length, 1);
assert.match(
    formatCode,
    /match validate_radix radix:[\s\S]*InvalidRadix radix[\s\S]*if negative 1 0[\s\S]*string_alloc_region length[\s\S]*OutOfMemory[\s\S]*store_u8 base '-'[\s\S]*string_finish region length/,
    'signed and unsigned conversions must share a single allocation that includes the sign',
);

const integerChecks = parseCode.slice(parseCode.indexOf("pub enum IntegerParseError:"), parseCode.indexOf("fn legacy_integer "));
for (const type of ["u8", "i32", "i64", "u128", "i128"]) {
    for (const argument of ["NumberText", "i32 fn NumberText"]) {
        const signature = `pub fn parse %fn ${argument} Result ${type} IntegerParseError `;
        assert.equal(integerChecks.split(signature).length - 1, 1, signature);
    }
}
assert.doesNotMatch(integerChecks, /Result::Err\s+1\b/, 'the typed integer parsers must preserve the cause of failure');

for (const kind of [
    "InvalidRadix", "InvalidRange", "EmptyInput", "SignWithoutDigits",
    "UnexpectedPrefix", "InvalidDigit", "PositiveOverflow", "NegativeOverflow", "NegativeUnsigned",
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
assert.match(parseSrc, /fn legacy_integer <\.T> %fn Result \.T IntegerParseError Result \.T i32 [\s\S]*Result::Err _:\s*Result::Err 1/);
assert.equal((parseCode.match(/Result::Err\s+1\b/g) || []).length, 1, 'only the compatibility adapter can erase error details');
assert.equal((parseCode.match(/^\s*legacy_integer parsed$/gm) || []).length, 5, 'each range or radix adapter converts the typed result once');
assert.match(
    integerChecks,
    /fn\s+parse_magnitude[\s\S]*validate_integer_input radix digits unsigned[\s\S]*u128_divrem_small u128_max radix[\s\S]*u128_can_mul_add_small[\s\S]*u128_add_small[\s\S]*u128_mul_small/,
    'check the whole input interval, then check overflow before each multiply-add',
);
assert.match(integerChecks, /if i128_fits_i64 value:[\s\S]*Result::Ok \(%i64 cast value\)/);
assert.match(integerChecks, /if i128_magnitude_allowed magnitude digits\.negative:[\s\S]*i128_from_u128_bits magnitude/);
assert.doesNotMatch(parseCode, /\bstr_slice(?:_result)?\b/, 'the integer parser must borrow the source interval');

assert.doesNotMatch(commonCode, /\b(?:fn|struct|enum)\s+/, `${commonRelPath} must stay as a small common facade`);
assert.match(formatCode, /\b(?:mem_ptr_addr|store_u8|RegionToken)\b/, 'string/integer/format must carry source-level raw memory evidence');
assert.doesNotMatch(integerCode, /\b(?:mem_ptr_addr|store_u8|load_u8|mem_copy|RegionToken)\b/, 'string/integer facade must not carry direct raw memory evidence');

console.log('alloc/string integer boundary regression passed');

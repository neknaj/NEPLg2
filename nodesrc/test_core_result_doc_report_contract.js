#!/usr/bin/env node

const assert = require('node:assert/strict');
const path = require('node:path');
const { parseFile } = require('./parser');

const repoRoot = path.resolve(__dirname, '..');
const parsed = parseFile(path.join(repoRoot, 'stdlib', 'core', 'result.nepl'));

const expected = [
    { name: 'core_result_basic', count: 5 },
    { name: 'core_result_map', count: 2 },
    { name: 'core_result_and_then', count: 2 },
    { name: 'core_result_uwok', count: 1 },
];

const rejected = parsed.doctests.filter((test) => test.tags.includes('compile_fail'));
for (const [code, pattern] of [
    ['type.generic_constraint.conflict', /Result i32 i32 Result::Err "text"/],
    ['type.annotation.mismatch', /let other %Result i32 i32 r/],
    ['type.return.mismatch', /fn read %fn void Result i32 i32/],
    ['resource.cell.moved', /%Result LocalToken str/],
    ['resource.cell.moved', /%Result i32 LocalToken/],
]) {
    const matching = rejected.filter((test) => pattern.test(test.code));
    assert.equal(matching.length, 1, `missing or duplicate diagnostic example for ${code}`);
    assert.deepEqual(matching[0].diag_codes, [code]);
}

const doctestCode = parsed.doctests.map((doctest) => doctest.code).join('\n');
assert.doesNotMatch(
    doctestCode,
    /\b(?:map|map_err|and_then)<[^>\r\n]+>/,
    'core/result doctests must use typed locals or result annotations instead of map/map_err/and_then generic postfixes',
);

for (const { name, count } of expected) {
    const reports = parsed.doctests.filter((test) => test.code.includes(`test_report_new "${name}"`));
    assert.equal(reports.length, 1, `missing or duplicate report ${name}`);
    const [doctest] = reports;
    assert.deepEqual(doctest.tags, ['stdio', 'normalize_newlines']);
    assert.equal(doctest.ret, null, `${name} must not use ret as test-success metadata`);
    assert.equal(doctest.exit_code, 0, `${name} must pin exit_code: 0`);
    assert.match(
        doctest.stdout,
        new RegExp(`^test_report name="${name}" count=${count} failed=0\\n`),
        `${name} must pin canonical stdout report`,
    );
    assert.match(doctest.code, new RegExp(`test_report_new "${name}"`), `${name} must construct a named TestReport`);
    assert.match(doctest.code, /test_report_print_stdout report/, `${name} must print the report`);
    assert.match(doctest.code, /test_report_exit_code shown/, `${name} must derive exit code from the shown report`);
    assert.doesNotMatch(doctest.code, /checks_exit_code\s+checks/, `${name} must not hide report details behind checks_exit_code`);
}

console.log('core result doc report contract passed');

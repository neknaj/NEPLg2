#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { fnSignaturePattern, stripNeplComments, structFieldPattern } = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const modulePaths = {
    root: 'stdlib/std/test.nepl',
    types: 'stdlib/std/test/types.nepl',
    assertion: 'stdlib/std/test/assertion.nepl',
    report: 'stdlib/std/test/report.nepl',
};

function readModule(relPath) {
    return fs.readFileSync(path.join(repoRoot, relPath), 'utf8');
}

function stripComments(src) {
    return stripNeplComments(src);
}

const rootSrc = readModule(modulePaths.root);
const typesSrc = readModule(modulePaths.types);
const assertionSrc = readModule(modulePaths.assertion);
const reportSrc = readModule(modulePaths.report);

const rootCode = stripComments(rootSrc);
const typesCode = stripComments(typesSrc);
const assertionCode = stripComments(assertionSrc);
const reportCode = stripComments(reportSrc);
const code = [rootCode, typesCode, assertionCode, reportCode].join('\n');

const forbidden = [
    /\bunwrap\b/,
    /\bunwrap_ok\b/,
    /\bunwrap_err\b/,
    /\buwok\b/,
    /\buwerr\b/,
    /#intrinsic\s+"unreachable"/,
    /\btest_print_fail\b/,
    /\btest_checked\b/,
    /\bnoshadow\s+test_fail\b/,
    /\bprintln_color\b/,
];

for (const pattern of forbidden) {
    assert.doesNotMatch(code, pattern, 'std/test modules must not use unsafe unwrap helpers in implementation code');
}

const obsoleteVecAccumulator = [
    /#import\s+"alloc\/collections\/vec"\s+as\s+v/,
    /\bVec\s+Result\s+unit\s+str\b/,
    /\bchecks_empty_vec\b/,
    /\bchecks_has_err_loop\b/,
    /\bchecks_summary_loop\b/,
    /\bchecks_print_human_loop\b/,
    /\bload\s+%Result\s+unit\s+str\b/,
];

for (const pattern of obsoleteVecAccumulator) {
    assert.doesNotMatch(code, pattern, 'std/test must not reintroduce the raw Vec<Result<(),str>> accumulator');
}

assert.doesNotMatch(code, /struct\s+Checks:/, 'std/test must not keep the old Checks type as the primary report model');

assert.match(rootCode, /pub\s+#import\s+"\.\/test\/types"\s+as\s+@merge/, 'std/test root must re-export test types through the facade export surface');
assert.match(rootCode, /pub\s+#import\s+"\.\/test\/assertion"\s+as\s+@merge/, 'std/test root must re-export assertion helpers through the facade export surface');
assert.match(rootCode, /pub\s+#import\s+"\.\/test\/report"\s+as\s+@merge/, 'std/test root must re-export report helpers through the facade export surface');
assert.doesNotMatch(rootCode, /\b(enum|struct|fn)\b/, 'std/test root must remain a facade without implementation bodies');

assert.match(typesCode, /enum\s+AssertionStatus:[\s\S]*Passed[\s\S]*Failed/, 'std/test/types must model assertion status as an enum');
assert.match(typesCode, /enum\s+AssertionKind:[\s\S]*Bool[\s\S]*EqI32[\s\S]*NeBool[\s\S]*StrEq[\s\S]*OkI32[\s\S]*ErrI32[\s\S]*Manual/, 'std/test/types must model assertion kind as an enum');
function assertStructure(name, fields) {
    const pattern = [`struct\\s+`+name+':', ...Object.entries(fields).map(([field, type]) => structFieldPattern(field, type))];
    assert.match(typesCode, new RegExp(pattern.join('[\\s\\S]*')), `${name} must retain its structured fields`);
    assert.doesNotMatch(typesCode, new RegExp(`impl\\s+Copy\\s+for\\s+${name}:`), `${name} must not shallow-copy report strings`);
}
assertStructure('TestAssertion', { kind: 'AssertionKind', status: 'AssertionStatus', label: 'str', expected: 'str', actual: 'str', message: 'str' });
assertStructure('TestReport', { name: 'str', count: 'i32', failed_count: 'i32', lines: 'str', legacy_summary: 'str', legacy_human: 'str' });
assert.doesNotMatch(code, /\btest_(?:consume_(?:str|i32)|(?:assertion|report)_release)\b/, 'terminal uses must consume the value directly');

assert.match(assertionCode, /#import\s+"std\/test\/types"\s+as\s+\*/, 'assertions use typed data');
for (const type of ['i32', 'str']) {
    assert.match(assertionCode, new RegExp(fnSignaturePattern('assert_eq', ['str', type, type], 'TestAssertion', { public: true, noshadow: true })));
    assert.match(assertionCode, new RegExp(fnSignaturePattern('check_eq', [type, type], 'Result unit str', { public: true })));
}

function reportBody(name, params, result, impure = false) {
    const signature = fnSignaturePattern(name, params, result, { public: true, effect: impure ? 'impure' : 'pure' });
    const match = reportCode.match(new RegExp(signature + '[^\\n]*\\n((?:[ \\t]+[^\\n]*\\n?)+)'));
    assert.ok(match, `missing implementation of ${name} with parameters ${params.join(', ')}`);
    return match[1];
}
assert.match(reportCode, /#import\s+"std\/test\/types"\s+as\s+\*/, 'std/test/report must use typed report data');
const push = reportBody('test_report_push', ['TestReport', 'TestAssertion'], 'TestReport', true);
assert.match(push, /match\s+assertion\.status:[\s\S]*AssertionStatus::Failed:\s*math::add\s+report\.failed_count\s+1/);
assert.match(push, /test_report_assertion_line\s+report\.count\s+&assertion[\s\S]*let\s+_\s+assertion/);
const render = reportBody('test_report_render', ['&TestReport'], 'str');
assert.match(render, /json::quote\s+\*get_ref\s+report\s+"name"[\s\S]*sb_append\s+\*get_ref\s+report\s+"lines"/);
assert.doesNotMatch(render, /\bprint(?:ln)?\b/);
assert.match(reportBody('test_report_print_stdout', ['TestReport'], 'TestReport', true), /print\s+test_report_render\s+&report/);
assert.match(reportBody('test_report_exit_code', ['TestReport'], 'i32'), /test_report_has_failure\s+&report[\s\S]*let\s+_\s+report[\s\S]*code/);
assert.match(reportBody('checks_push', ['TestReport', 'Result unit str'], 'TestReport', true), /test_report_push\s+report\s+r/);
assert.match(reportBody('test_report_push', ['TestReport', 'Result unit str'], 'TestReport', true), /test_assertion_from_result\s+"result"\s+r/);

console.log('stdlib std/test unsafe unwrap regression passed');

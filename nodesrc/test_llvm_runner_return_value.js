#!/usr/bin/env node

const assert = require('node:assert/strict');
const {
    applyDoctestExpectations,
    buildLlvmRunResult,
    extractDiagSpansFromCompileError,
    llvmProgramTrapped,
    llvmReturnValueFromProcessResult,
} = require('./tests');

assert.equal(llvmReturnValueFromProcessResult({ code: 0, signal: null }), 0);
assert.equal(llvmReturnValueFromProcessResult({ code: 123, signal: null }), 123);
assert.equal(llvmReturnValueFromProcessResult({ code: null, signal: 'SIGSEGV' }), null);
assert.equal(llvmReturnValueFromProcessResult({ code: -1, signal: null }), null);

const testCase = {
    id: 'llvm-return-smoke',
    file: 'inline.nepl',
    index: 1,
    tags: [],
    expected_ret: 123,
};
for (const code of [0, 1, 123, -1, null]) {
    const ordinary = buildLlvmRunResult(
        { ...testCase, tags: ['should_panic'] },
        1, 'out.ll', 'out.exe', { code, signal: null }, Date.now(),
    );
    assert.equal(ordinary.ok, false, `exit code ${code} is not a trap`);
}
for (const signal of ['SIGILL', 'SIGTRAP', 'SIGABRT']) {
    const result = buildLlvmRunResult(
        { ...testCase, tags: ['should_panic'] },
        1, 'out.ll', 'out.exe', { code: null, signal }, Date.now(),
    );
    assert.equal(result.ok, true, signal);
}
for (const code of [0xc000001d, -1073741795, 0x80000003]) {
    assert.equal(llvmProgramTrapped({ code }, 'win32'), true);
    assert.equal(llvmProgramTrapped({ code }, 'linux'), false);
}
assert.equal(llvmProgramTrapped({ code: 0xc0000005 }, 'win32'), false);
assert.equal(llvmProgramTrapped({ signal: 'SIGKILL' }), false);
assert.equal(llvmProgramTrapped({ signal: 'SIGSEGV' }), false);
assert.equal(llvmProgramTrapped({ signal: 'SIGILL', timeout: {} }), false);

const runResult = buildLlvmRunResult(
    testCase,
    1,
    'out.ll',
    'out.exe',
    { code: 123, signal: null, stdout: '', stderr: '' },
    Date.now(),
);
assert.equal(runResult.return_value, 123);
assert.equal(runResult.status, 'pass');

const checked = applyDoctestExpectations(runResult, testCase);
assert.equal(checked.ok, true);
assert.equal(checked.status, 'pass');

const compileOnly = applyDoctestExpectations(
    { ok: true, status: 'pass', phase: 'compile_llvm_cli', tags: [] },
    testCase,
    { llvmCompileOnly: true },
);
assert.equal(compileOnly.ok, true);
assert.equal(compileOnly.status, 'pass');

const signaled = buildLlvmRunResult(
    testCase,
    1,
    'out.ll',
    'out.exe',
    { code: null, signal: 'SIGSEGV', stdout: '', stderr: 'segfault' },
    Date.now(),
);
assert.equal(signaled.return_value, null);
assert.equal(signaled.ok, false);

const timedOut = buildLlvmRunResult(
    testCase,
    1,
    'out.ll',
    'out.exe',
    {
        code: -1,
        signal: 'SIGKILL',
        stdout: '',
        stderr: 'command timeout after 10ms',
        timeout: { after_ms: 10, elapsed_ms: 11, command: ['out.exe'] },
    },
    Date.now(),
);
assert.equal(timedOut.ok, false);
assert.equal(timedOut.status, 'error');
assert.equal(timedOut.timeout.after_ms, 10);
assert.equal(timedOut.timeout.last_phase, 'run_llvm_cli');

const diagSpans = extractDiagSpansFromCompileError(
    'Error: failed to typecheck module for llvm lowering: [resolve.identifier.undefined] undefined identifier (file=0, start=38, end=50)',
    {
        source: '#entry main\nfn main <()->i32> ():\n    missing_name\n',
    },
);
assert.deepEqual(diagSpans, [{ file: '/virtual/entry.nepl', line: 3, col: 5 }]);

console.log('llvm runner return value regression passed');

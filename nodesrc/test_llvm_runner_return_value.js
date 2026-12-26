#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {
    applyDoctestExpectations,
    buildLlvmRunResult,
    compareWasmLlvmResults,
    extractDiagSpansFromCompileError,
    llvmProgramTrapped,
    llvmExitCodeFromProcessResult,
} = require('./tests');

assert.equal(llvmExitCodeFromProcessResult({ code: 0, signal: null }), 0);
assert.equal(llvmExitCodeFromProcessResult({ code: 123, signal: null }), 123);
assert.equal(llvmExitCodeFromProcessResult({ code: null, signal: 'SIGSEGV' }), null);
assert.equal(llvmExitCodeFromProcessResult({ code: -1, signal: null }), null);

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

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'nepl-return-'));
const executable = path.join(dir, 'out.exe');
function result(code, options = testCase) {
    return buildLlvmRunResult(
        options, 1, 'out.ll', executable,
        { code, posixStatus: true, signal: null, stdout: '', stderr: '' },
        Date.now(),
    );
}

try {
    // 同じ終了コードでも、戻り値の記録前に終了した場合は成功として扱わない。
    assert.match(result(0).error, /before .*returned/);
    const command = result(123, { tags: [], expected_exit_code: 123 });
    assert.equal(command.exit_code, 123);
    assert.equal(command.return_value, null);
    for (const size of [0, 1, 3, 5]) {
        fs.writeFileSync(executable + '.ret', Buffer.alloc(size));
        assert.match(result(0).error, /incomplete/);
    }
    for (const value of [0, 123, 256, 65536, -1, -2147483648, 2147483647]) {
        const bytes = Buffer.alloc(4);
        bytes.writeInt32LE(value);
        fs.writeFileSync(executable + '.ret', bytes);
        const entry = { ...testCase, expected_ret: value };
        const recorded = result(value & 255, entry);
        assert.equal(recorded.return_value, value);
        assert.equal(recorded.exit_code, value & 255);
        assert.equal(applyDoctestExpectations(recorded, entry).ok, true);
        assert.equal(result((value + 1) & 255, entry).ok, false);

        const wasm = { id: entry.id, tags: [], status: 'pass', phase: 'run', return_value: value };
        assert.equal(compareWasmLlvmResults([wasm], [recorded])[0].ok, true);
        assert.equal(compareWasmLlvmResults([{ ...wasm, return_value: value + 1 }], [recorded])[0].ok, false);
    }
} finally {
    fs.rmSync(dir, { recursive: true, force: true });
}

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

const source = '#entry main\nfn main %fn void i32 \\void:\n    missing_name\n';
const start = source.indexOf('missing_name');
const diagSpans = extractDiagSpansFromCompileError(
    `Error: failed to typecheck module for llvm lowering: [resolve.identifier.undefined] undefined identifier (file=0, start=${start}, end=${start + 'missing_name'.length})`,
    { source },
);
assert.deepEqual(diagSpans, [{ file: '/virtual/entry.nepl', line: 3, col: 5 }]);

console.log('llvm runner return value regression passed');

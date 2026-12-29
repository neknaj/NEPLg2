#!/usr/bin/env node
'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { createPartialOutput, recoverPartialOutput, supervisedJournal } = require('./doctest_progress');

const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'nepl-doctest-progress-'));
const output = path.join(directory, '監視 1.json');
const file = path.join(directory, 'records.jsonl');
const metadata = { schema: 'neplg2-doctest/v1', runner: 'all', scan: { inputs: ['tests'] } };
const results = [
    {
        id: '合格', status: 'pass', phase: 'run', stdout: 'a\nb', compiler: { distDir: 'dist' },
        timing: {
            compiler_session_cache_before: { files: ['a'] },
            compiler_session_cache_after: { files: ['b'] },
            compiler_session_prewarm_cache_before: { files: ['c'] },
            compiler_session_prewarm_cache_after: { files: ['d'] },
            compile_ms: 3,
        },
    },
    { id: '失敗', status: 'fail', phase: 'compile_llvm_cli', error: 'Error: 型', stderr: '差異' },
    { id: '中断', status: 'error', phase: 'compile', timeout: { last_phase: 'compile' }, error: 'timeout' },
];
function readReport() {
    return JSON.parse(fs.readFileSync(output, 'utf8'));
}

function verifyRecovery() {
    const rows = [];
    const { writePartialOutput } = createPartialOutput(output, metadata, rows, 4, file);
    writePartialOutput('started');
    let previous;
    for (const row of results) {
        previous = fs.readFileSync(output);
        rows.push(row);
        writePartialOutput('progress');
        const live = readReport();
        assert.equal(live.progress.completed_results, rows.length);
        assert.deepEqual(live.results[0], { ...results[0], timing: { compile_ms: 3 } });
        assert.deepEqual(live.results.slice(1), rows.slice(1));
    }
    const expected = { ...readReport(), results };
    assert.deepEqual(expected.top_issues.map(issue => issue.id), ['中断', '失敗']);
    assert.equal(expected.summary.timed_out, 1);
    const completeRows = fs.readFileSync(file);
    assert.equal(completeRows.toString().split('\n').length, results.length + 1);

    // 追記後、監視用 JSON の置換前に停止した場合も最後の確定行を回収する。
    fs.writeFileSync(output, previous);
    fs.appendFileSync(file, Buffer.from('["未確定').subarray(0, -1));
    recoverPartialOutput({ output, file });
    assert.deepEqual(readReport(), expected);
    assert.ok(!fs.existsSync(file));

    // 確定行の破損は末尾の未確定行と区別し、元の成果物とログを残す。
    fs.writeFileSync(file, completeRows);
    fs.appendFileSync(file, '{\n');
    assert.throws(() => recoverPartialOutput({ output, file }), SyntaxError);
    assert.deepEqual(readReport(), expected);
    assert.ok(fs.existsSync(file));
}

function verifyDelayedRecording() {
    const log = path.join(directory, 'delayed.jsonl');
    const rows = [];
    const { writePartialOutput } = createPartialOutput(output, metadata, rows, 4, log);
    writePartialOutput('started');
    rows.push(results[1]);
    writePartialOutput('progress');
    assert.ok(!fs.existsSync(log));
    assert.deepEqual(readReport().results, rows);
    const earlier = fs.readFileSync(output);
    rows.push(results[0]);
    writePartialOutput('progress');
    rows.push(results[2]);
    writePartialOutput('progress');
    const records = fs.readFileSync(log, 'utf8').trimEnd().split('\n');
    assert.deepEqual(records.map(record => JSON.parse(record)[0]), [1, 2]);

    // 最初の追記中に停止した場合、既に公表済みの LLVM の結果を保持する。
    fs.writeFileSync(output, earlier);
    fs.writeFileSync(log, records[0].slice(0, 5));
    recoverPartialOutput({ output, file: log });
    assert.deepEqual(fs.readFileSync(output), earlier);

    fs.writeFileSync(log, records.join('\n') + '\n');
    recoverPartialOutput({ output, file: log });
    assert.deepEqual(readReport().results, rows);
    assert.equal(readReport().progress.completed_results, 3);

    // 監視用 JSON の確定行を短いログで消去したり、同じ位置の失敗を合格に変更したりしない。
    const published = fs.readFileSync(output);
    fs.writeFileSync(log, records[0] + '\n');
    assert.throws(() => recoverPartialOutput({ output, file: log }), /Incomplete doctest progress records/);
    assert.deepEqual(fs.readFileSync(output), published);
    assert.ok(fs.existsSync(log));
    for (const change of [{ status: 'pass' }, { id: '別の検査' }]) {
        const row = JSON.parse(records[1]);
        Object.assign(row[2], change);
        fs.writeFileSync(log, [records[0], JSON.stringify(row)].join('\n') + '\n');
        assert.throws(() => recoverPartialOutput({ output, file: log }), /Invalid doctest progress record/);
        assert.deepEqual(fs.readFileSync(output), published);
        assert.ok(fs.existsSync(log));
    }

    fs.writeFileSync(log, [records[0], records[0]].join('\n') + '\n');
    assert.throws(() => recoverPartialOutput({ output, file: log }), /Invalid doctest progress record/);
}

function verifySupervisor() {
    const env = { ...process.env, GITHUB_ACTIONS: 'true', NEPL_TEST_PROGRESS_FLUSH_EVERY: '1' };
    const command = process.execPath;
    const args = [path.join(__dirname, 'tests.js'), '-o', output];
    assert.ok(supervisedJournal({ command, args }, env));
    assert.equal(supervisedJournal({ command, args: ['other.js', '-o', output] }, env), null);
    assert.equal(supervisedJournal({ command, args }, { ...env, GITHUB_ACTIONS: 'false' }), null);
    assert.equal(supervisedJournal({ command, args }, { ...env, NEPL_TEST_PROGRESS_FLUSH_EVERY: '2' }), null);

    for (const name of ['ci_timeout.js', 'doctest_progress.js']) {
        fs.copyFileSync(path.join(__dirname, name), path.join(directory, name));
    }
    const fixture = path.join(directory, 'tests.js');
    // コンパイラを起動せずに監督プロセスと子プロセスの受け渡しだけを検査する。
    fs.writeFileSync(fixture, `
        const fs = require('node:fs');
        const assert = require('node:assert/strict');
        const { createPartialOutput, writeJsonFileAtomic } = require('./doctest_progress');
        const [flag, output, mode] = process.argv.slice(2);
        const rows = [];
        const metadata = ${JSON.stringify(metadata)};
        const { writePartialOutput, writeFinalOutput } = createPartialOutput(output, metadata, rows, 4);
        writePartialOutput('started');
        for (const row of ${JSON.stringify(results)}) {
            rows.push(row);
            writePartialOutput('progress');
        }
        const live = JSON.parse(fs.readFileSync(output, 'utf8'));
        assert.equal(Boolean(live.results[0].timing.compiler_session_cache_before), mode === 'direct');
        if (mode === 'stopped') {
            writePartialOutput('error');
            process.exit(7);
        }
        const report = { ...metadata, partial: false, results: [...rows, { id: 'comparison' }] };
        if (mode === 'published') writeJsonFileAtomic(output, report);
        else if (mode === 'finished') writeFinalOutput(report);
    `);
    for (const mode of ['direct', 'stopped', 'published', 'finished']) {
        const supervisor = mode === 'direct' ? [] :
            [path.join(directory, 'ci_timeout.js'), '--minutes', '1', '--', command];
        const child = spawnSync(command, [...supervisor, fixture, '-o', output, mode], { env, encoding: 'utf8' });
        assert.equal(child.status, mode === 'stopped' ? 7 : 0, child.stderr);
        const report = readReport();
        if (mode === 'stopped' || mode === 'direct') {
            assert.equal(report.partial, true);
            assert.equal(report.partial_reason, mode === 'stopped' ? 'error' : 'progress');
            assert.deepEqual(report.results, results);
        } else {
            assert.equal(report.partial, false);
            assert.deepEqual(report.results, [...results, { id: 'comparison' }]);
        }
        assert.equal(fs.readdirSync(directory).filter(name => name.startsWith('.') && name.endsWith('.jsonl')).length, 0);
    }
}

try {
    verifyRecovery();
    verifyDelayedRecording();
    verifySupervisor();
    console.log('doctest progress recovery passed');
} finally {
    fs.rmSync(directory, { recursive: true, force: true });
}

'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { randomUUID } = require('node:crypto');

function isTimeoutResult(result) {
    return Boolean(result && typeof result.timeout === 'object' && result.timeout !== null);
}

function summarize(results) {
    let passed = 0;
    let failed = 0;
    let errored = 0;
    let timedOut = 0;
    let timeoutFailed = 0;
    let timeoutErrored = 0;
    let nonTimeoutFailed = 0;
    let nonTimeoutErrored = 0;
    for (const r of results) {
        const isTimeout = isTimeoutResult(r);
        if (isTimeout) timedOut++;
        if (r.status === 'pass') {
            passed++;
        } else if (r.status === 'fail') {
            failed++;
            if (isTimeout) timeoutFailed++;
            else nonTimeoutFailed++;
        } else {
            errored++;
            if (isTimeout) timeoutErrored++;
            else nonTimeoutErrored++;
        }
    }
    return {
        total: results.length,
        passed,
        failed,
        errored,
        timed_out: timedOut,
        timeout_failed: timeoutFailed,
        timeout_errored: timeoutErrored,
        non_timeout_failed: nonTimeoutFailed,
        non_timeout_errored: nonTimeoutErrored,
    };
}

function hasDoctestFailures(summary, timeoutNonfatal) {
    if (timeoutNonfatal) return summary.non_timeout_failed > 0 || summary.non_timeout_errored > 0;
    return summary.failed > 0 || summary.errored > 0;
}

function writeJsonFileAtomic(outAbs, obj) {
    const dir = path.dirname(outAbs);
    fs.mkdirSync(dir, { recursive: true });
    const base = path.basename(outAbs);
    const tmp = path.join(
        dir,
        `.${base}.${process.pid}.${Date.now()}.${Math.random().toString(16).slice(2)}.tmp`,
    );
    fs.writeFileSync(tmp, JSON.stringify(obj, null, 2));
    fs.renameSync(tmp, outAbs);
}

function pickTopIssues(results, limit) {
    const failed = results.filter(r => r.status === 'fail');
    const errored = results.filter(r => r.status === 'error');
    const ordered = [...errored, ...failed];
    return ordered.slice(0, limit).map((r) => ({
        id: r.id,
        status: r.status,
        phase: r.phase || null,
        error: summarizeError(r.error),
    }));
}

function stripAnsi(s) {
    return String(s || '').replace(/\x1b\[[0-?]*[ -/]*[@-~]/g, '');
}

function summarizeError(raw) {
    if (!raw) return null;
    const lines = stripAnsi(raw)
        .replace(/\r\n/g, '\n')
        .split('\n')
        .map((l) => l.trim())
        .filter((l) => l.length > 0);
    if (lines.length === 0) return null;
    const explicit = lines.find((l) => /^Error:\s+/i.test(l));
    if (explicit) return explicit.slice(0, 240);
    const fatal = lines.find((l) => /\berror\b/i.test(l));
    if (fatal) return fatal.slice(0, 240);
    return lines.slice(0, 3).join(' | ').slice(0, 240);
}

function collectResolvedDistDirs(results) {
    const dirs = new Set();
    for (const r of results) {
        const d = r?.compiler?.distDir;
        if (typeof d === 'string' && d.length > 0) dirs.add(d);
    }
    return Array.from(dirs).sort();
}

function doctestCommand(options) {
    if (!/^node(?:\.exe)?$/i.test(path.basename(options.command))) return null;
    const { args } = options;
    if (!args[0] || path.resolve(args[0]) !== path.join(__dirname, 'tests.js')) return null;
    const outputIndex = args.lastIndexOf('-o');
    if (outputIndex < 0 || !args[outputIndex + 1]) return null;
    return {
        output: path.resolve(args[outputIndex + 1]),
        timeoutNonfatal: args.includes('--timeout-nonfatal'),
    };
}

// 監督プロセスが子プロセスの終了後に成果物を回収できる CI だけで追記ログを使う。
function supervisedJournal(options, env) {
    if (env.GITHUB_ACTIONS !== 'true' || env.NEPL_TEST_PROGRESS_FLUSH_EVERY !== '1') return null;
    const command = doctestCommand(options);
    if (!command) return null;
    const { output } = command;
    return {
        output,
        parent: process.pid,
        file: path.join(path.dirname(output), `.${path.basename(output)}.${randomUUID()}.jsonl`),
    };
}

function progressFields(partialResults, expectedResults, reason, generatedAt) {
    const last = partialResults.at(-1);
    return {
        generated_at: generatedAt,
        partial: true,
        partial_reason: reason,
        resolved_dist_dirs: collectResolvedDistDirs(partialResults),
        progress: {
            completed_results: partialResults.length,
            expected_results: expectedResults,
            last_result_id: last?.id || null,
            last_result_status: last?.status || null,
            last_result_phase: last?.phase || null,
        },
        summary: summarize(partialResults),
        top_issues: pickTopIssues(partialResults, 5),
    };
}

// 監視用には診断、入出力、各段階の所要時間を残す。キャッシュの全統計は追記ログに保持する。
function monitorResult(result) {
    if (!result.timing) return result;
    let timing;
    for (const key of [
        'compiler_session_cache_before',
        'compiler_session_cache_after',
        'compiler_session_prewarm_cache_before',
        'compiler_session_prewarm_cache_after',
    ]) {
        if (result.timing[key] == null) continue;
        timing ??= { ...result.timing };
        delete timing[key];
    }
    return timing ? { ...result, timing } : result;
}

function journalForOutput(outAbs) {
    const raw = process.env.NEPL_TEST_PROGRESS_JOURNAL;
    if (!raw) return null;
    const journal = JSON.parse(raw);
    return journal.parent === process.ppid && journal.output === outAbs ? journal.file : null;
}

function createPartialOutput(outAbs, metadata, partialResults, expectedResults, journal = journalForOutput(outAbs)) {
    const monitor = [];
    let recording = false;
    const writePartialOutput = (reason) => {
        const generatedAt = new Date().toISOString();
        while (journal && monitor.length < partialResults.length) {
            const index = monitor.length;
            const result = partialResults[index];
            const visible = monitorResult(result);
            // 最初の統計を含む結果までは、完全な行が監視用 JSON に残る。
            // それ以降は先に追記し、監視用 JSON の置換前に中断しても確定行を回収できるようにする。
            if (recording || visible !== result) {
                fs.appendFileSync(journal, JSON.stringify([index, generatedAt, result]) + '\n', {
                    flag: recording ? 'a' : 'wx',
                });
                recording = true;
            }
            monitor.push(visible);
        }
        const results = journal ? monitor : partialResults;
        writeJsonFileAtomic(outAbs, {
            ...metadata,
            ...progressFields(results, expectedResults, reason, generatedAt),
            results,
        });
    };
    const writeFinalOutput = (report) => {
        writeJsonFileAtomic(outAbs, report);
        if (recording) fs.unlinkSync(journal);
    };
    return { writePartialOutput, writeFinalOutput };
}

function recoverPartialOutput({ output, file }) {
    if (!fs.existsSync(file)) return;
    const report = JSON.parse(fs.readFileSync(output, 'utf8'));
    // 最終 JSON の置換後、ログの削除前に中断した場合は、確定済みの比較結果や tree の結果を優先する。
    if (report.partial === true) {
        const rows = fs.readFileSync(file, 'utf8').split('\n');
        // 最後の改行より後は未確定である。途中の確定済みの行は必ず解析する。
        rows.pop();
        let results;
        let generatedAt;
        for (const [i, row] of rows.entries()) {
            const entry = JSON.parse(row);
            const index = entry?.[0];
            if (!Array.isArray(entry) || !Number.isInteger(index) || index < 0 ||
                (results ? index !== results.length : index > report.results.length) ||
                typeof entry[1] !== 'string' || !entry[2]?.id ||
                (index < report.results.length && (
                    report.results[index].id !== entry[2].id ||
                    report.results[index].status !== entry[2].status
                ))) {
                throw new Error(`Invalid doctest progress record in ${file} at line ${i + 1}`);
            }
            results ??= report.results.slice(0, index);
            generatedAt = entry[1];
            results.push(entry[2]);
        }
        // 監視用 JSON に公表済みの行を、短いログで上書きしてはならない。
        if (results && results.length < report.results.length) {
            throw new Error(`Incomplete doctest progress records in ${file}`);
        }
        if (results) {
            const fields = report.progress.completed_results === results.length
                ? {}
                : progressFields(results, report.progress.expected_results, 'progress', generatedAt);
            writeJsonFileAtomic(output, { ...report, ...fields, results });
        }
    }
    fs.unlinkSync(file);
}

module.exports = {
    isTimeoutResult, summarize, pickTopIssues, stripAnsi, collectResolvedDistDirs,
    writeJsonFileAtomic, createPartialOutput, supervisedJournal, recoverPartialOutput,
    doctestCommand, hasDoctestFailures,
};

#!/usr/bin/env node
'use strict';

// LLVM 用のコンパイラに渡す本文・相対 import の起点・生成物の配置を検査する。
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { test } = require('node:test');
const { runCommand, runSingleLlvmCli } = require('./tests');

function setup(t) {
    const owner = fs.mkdtempSync(path.resolve(os.tmpdir(), 'nepl-doctest-'));
    t.after(() => fs.rmSync(owner, { recursive: true, force: true }));
    // 旧処理で ../../ を解決しても、この試験の所有する領域内に収まる深さにする。
    const temporary = path.join(owner, 'scratch', 'cases');
    const document = path.join(owner, '資料', 'tests', 'compiler', 'backend.n.md');
    const frontend = path.join(owner, '資料', 'examples', 'compiler', 'rpn', 'frontend.nepl');
    const nested = path.join(path.dirname(frontend), 'nodes', 'constant.nepl');
    fs.mkdirSync(temporary, { recursive: true });
    fs.mkdirSync(path.dirname(document), { recursive: true });
    fs.mkdirSync(path.dirname(nested), { recursive: true });
    fs.writeFileSync(document, '# 式の評価\n');
    fs.writeFileSync(frontend, '#import "./nodes/constant" as value\n');
    fs.writeFileSync(nested, 'pub fn answer %fn void i32 \\void:\n    73\n');
    t.mock.method(os, 'tmpdir', () => temporary);
    const c = {
        id: 'relative-import::doctest#1',
        file: path.relative(process.cwd(), document),
        index: 1,
        tags: [],
        source: '#entry main\n#target core\n#import "../../examples/compiler/rpn/frontend" as rpn\n'
            + '// 入力例\nfn main %fn void i32 \\void:\n    73\n',
        stdin: '実行時の入力\n',
    };
    return { c, document, temporary };
}

test('LLVM は文書からの相対 import を元の位置で読み、生成物だけを一時領域に置く', async t => {
    const { c, document, temporary } = setup(t);
    const cwd = process.cwd();
    const before = process.env.NEPL_STDLIB_ROOT;
    process.env.NEPL_STDLIB_ROOT = 'stdlib';
    t.after(() => {
        if (before === undefined) delete process.env.NEPL_STDLIB_ROOT;
        else process.env.NEPL_STDLIB_ROOT = before;
    });
    let calls = 0;
    async function compile(command, args, options) {
        calls++;
        assert.equal(command, 'nepl-cli');
        assert.ok(!args.includes('--input'));
        assert.equal(options.stdinText, c.source);
        assert.equal(options.cwd, path.dirname(document));
        assert.equal(options.env.NEPL_STDLIB_ROOT, path.resolve('stdlib'));
        const out = args[args.indexOf('--output') + 1];
        assert.ok(path.isAbsolute(out));
        assert.equal(path.dirname(path.dirname(out)), temporary);
        assert.deepEqual(fs.readdirSync(path.dirname(out)), []);
        // 実際の子プロセスの作業ディレクトリと標準入力を確認する。
        const probe = String.raw`
            const fs = require('node:fs');
            const source = fs.readFileSync(0, 'utf8');
            const frontend = fs.readFileSync('../../examples/compiler/rpn/frontend.nepl', 'utf8');
            const nested = fs.readFileSync('../../examples/compiler/rpn/nodes/constant.nepl', 'utf8');
            process.stdout.write(JSON.stringify({ source, frontend, nested }));
        `;
        const result = await runCommand(process.execPath, ['-e', probe], options);
        assert.equal(result.code, 0, result.stderr);
        const files = JSON.parse(result.stdout);
        assert.equal(files.source, c.source);
        assert.match(files.frontend, /\.\/nodes\/constant/);
        assert.match(files.nested, /73/);
        fs.writeFileSync(out + '.ll', '; test\n');
        return result;
    }
    const result = await runSingleLlvmCli(c, 1, 'nepl-cli', { llvmCompileOnly: true, runCommand: compile });
    assert.equal(result.status, 'pass');
    assert.equal(calls, 1);
    assert.equal(process.cwd(), cwd);
    assert.deepEqual(fs.readdirSync(temporary), []);
    assert.deepEqual(fs.readdirSync(path.dirname(temporary)), ['cases']);
    assert.deepEqual(fs.readdirSync(path.dirname(document)), ['backend.n.md']);
});

test('LLVM コンパイルの例外でも一時領域を解放する', async t => {
    const { c, temporary } = setup(t);
    const error = new Error('compiler unavailable');
    const run = runSingleLlvmCli(c, 1, 'nepl-cli', {
        llvmCompileOnly: true,
        runCommand: async () => { throw error; },
    });
    await assert.rejects(run, error);
    assert.deepEqual(fs.readdirSync(temporary), []);
});

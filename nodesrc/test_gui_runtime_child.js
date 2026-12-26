#!/usr/bin/env node
"use strict";
const assert = require("node:assert/strict");
const { test } = require("node:test");
const { verifyChild } = require("./gui_test_runtime");

const expected = { success: { value: 12, calls: { run: 2 } } };
const write = value => `process.stdout.write(${JSON.stringify(JSON.stringify(value) + "\n")})`;
const probe = expression => verifyChild(["-e", expression], expected);

test("すべての結果を出力して正常終了するときに成功する", async () => {
    assert.deepEqual(await probe(write(expected)), expected);
});

test("正常終了でも結果の欠落、不完全な出力、余分な結果、呼び出し回数の相違を拒否する", async () => {
    await assert.rejects(probe("process.exit(0)"), /without reporting/);
    await assert.rejects(probe("process.stdout.write('{')"), SyntaxError);
    await assert.rejects(probe(write({})), assert.AssertionError);
    await assert.rejects(probe(write({ success: { value: 12, calls: { run: 1 } } })), assert.AssertionError);
    await assert.rejects(probe(`${write(expected)};${write(expected)}`), SyntaxError);
});

test("結果が一致しても非ゼロ終了と強制終了を拒否する", async () => {
    await assert.rejects(probe(`${write(expected)};process.exitCode = 1`), { code: 1 });
    await assert.rejects(probe(`${write(expected)};process.kill(process.pid, 'SIGTERM')`));
});

const { test }: typeof import("node:test") = require("node:test");
const { join, relative }: typeof import("node:path") = require("node:path");
const { tmpdir }: typeof import("node:os") = require("node:os");
const fs: typeof import("node:fs") = require("node:fs");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { runSingle } = require("./run_test.js");

const source = String.raw`#entry main
#target core
#no_prelude
#import "core/local_fixture" as fixture
fn main %fn void i32 \void:
    fixture::answer
`;

test("同じモジュール名を異なる標準ライブラリから読み込み、各版の実行結果を得る", async t => {
    const temp = fs.mkdtempSync(join(tmpdir(), "nepl-stdlib-"));
    const previous = process.env.NEPL_STDLIB_ROOT;
    t.after(() => {
        if (previous === undefined) delete process.env.NEPL_STDLIB_ROOT;
        else process.env.NEPL_STDLIB_ROOT = previous;
        fs.rmSync(temp, { recursive: true, force: true });
    });
    for (const answer of [17, 42, 17]) {
        const root = join(temp, String(answer));
        fs.mkdirSync(join(root, "core"), { recursive: true });
        fs.writeFileSync(join(root, "core", "local_fixture.nepl"), `pub fn answer %fn void i32 \\void: ${answer}\n`);
        process.env.NEPL_STDLIB_ROOT = answer === 42 ? relative(process.cwd(), root) : root;
        const result = await runSingle({ id: String(answer), source, expected_ret: answer });
        assert.equal(result.ok, true, JSON.stringify(result));
        assert.equal(result.return_value, answer);
    }
    process.env.NEPL_STDLIB_ROOT = join(temp, "missing");
    const result = await runSingle({ id: "missing", source, tags: ["compile_fail"] });
    assert.equal(result.ok, false);
    assert.equal(result.status, "error");
    assert.equal(result.phase, "load");
    assert.match(result.error, /stdlib root not found/);
});

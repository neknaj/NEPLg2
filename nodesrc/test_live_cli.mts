import { strict as assert } from "node:assert";
import { test } from "node:test";
import { compilerArtifact } from "./live/assets.mts";
import { workspace, update } from "./live_fixture.mts";

test("別プロセスで検査済みの変更だけを次の反復へ反映する", async t => {
    const { child, write, replace, erase } = workspace(t);
    const files = ["更新.nepl", "draw.rpn"];
    write(files[0], update("add x 1"));
    write(files[1], "x 2 *");
    const watch = child("check", "--watch", "--verbose", ...files);
    await watch.log(/^ready 1 checked=2 reused=0 changed=2$/);
    const run = child("jit", "--interactive");
    await run.log(/^loaded 1 changed=2 loads=2$/);
    await run.frame(2);
    await run.frame(4);
    replace(files[0], update("add x 5"));
    await watch.log(/^ready 2 checked=1 reused=1 changed=1$/);
    await run.log(/^loaded 2 changed=1 loads=3$/);
    await run.frame(14);
    write(files[0], update("add x true"));
    await run.log(/^rejected 3$/);
    write(files[1], "x 3 *");
    await run.log(/^rejected 4$/);
    await run.frame(24);
    const refused = child("jit");
    assert.equal(await refused.closed, 1);
    assert.deepEqual(refused.stdout, []);
    replace(files[0], update("add x 2"));
    await run.log(/^loaded 5 changed=2 loads=5$/);
    await run.frame(42);
    erase(files[0]);
    await run.log(/^rejected 6$/);
    await run.frame(48);
    write(files[0], new Uint8Array([0xc0, 0xff]));
    replace(files[0], update("sub x 1"));
    await run.log(/^loaded \d+ changed=1 loads=6$/);
    await run.frame(45);
    const once = child("jit", "--value", "8", ...files);
    assert.equal(await once.closed, 0);
    assert.deepEqual(once.stdout, ["21"]);
    const wrong = child("jit", files[1]);
    assert.equal(await wrong.closed, 1);
    assert.match(wrong.stderr.join("\n"), /different program/);
    assert.deepEqual(watch.stdout, []);
    run.quit();
    assert.equal(await run.closed, 0);
});

test("監視がない場合は入力を検査し、負の引数と反復回数を保持する", async t => {
    const { child, write } = workspace(t);
    write("main.rpn", "x 2 +");
    const run = child("jit", "main.rpn", "--value", "-5", "--frames", "3", "--interval", "0", "--verbose");
    assert.equal(await run.closed, 0);
    assert.deepEqual(run.stdout, ["-3", "-1", "1"]);
    assert.deepEqual(run.stderr, ["local checked=1 reused=0", "loaded 1 changed=1 loads=1"]);
    const invalid = child("jit", "main.rpn", "--value", "2147483648");
    assert.equal(await invalid.closed, 1);
    assert.match(invalid.stderr.join("\n"), /--value expects/);
});

test("未作成の依存ファイルの検出と変更、コマンドの終了コード", async t => {
    const { child, write, replace, erase } = workspace(t);
    write("main.nepl", `#entry main
#target std
#no_prelude
#import "./value" as *
fn main %fn void i32 \\void: value
`);
    const value = (n: number) => `pub fn value %fn void i32 \\void: ${n}\n`;
    const watch = child("check", "--watch", "--verbose");
    await watch.log(/^rejected 1$/);
    write("value.nepl", value(7));
    await watch.log(/^ready 2 checked=1 reused=0 changed=1$/);
    const first = child("jit");
    assert.equal(await first.closed, 7, first.stderr.join("\n"));
    replace("value.nepl", value(23));
    const second = child("jit", "main.nepl");
    assert.equal(await second.closed, 23, second.stderr.join("\n"));
    assert.deepEqual(second.stdout, []);
    erase("value.nepl");
    const missing = child("jit");
    assert.equal(await missing.closed, 1);
    assert.match(missing.stderr.join("\n"), /value\.nepl/);
    assert.deepEqual(watch.stdout, []);
});

test("外部コンパイラの置換と復元を検出し、不正な変更の間は従来の関数を使う", async t => {
    const { child, write, erase } = workspace(t);
    write("input.txt", "x 3 +");
    const compiler = await compilerArtifact("rpnc");
    write("custom.wasm", compiler);
    const watch = child("check", "--watch", "--verbose", "--compiler", "custom.wasm", "input.txt");
    await watch.log(/^ready 1 checked=1 reused=0 changed=1$/);
    const run = child("jit", "--interactive");
    await run.log(/^loaded 1 changed=1 loads=1$/);
    await run.frame(3);
    write("custom.wasm", new Uint8Array([0, 1, 2]));
    await run.log(/^rejected 2$/);
    await run.frame(6);
    erase("custom.wasm");
    await run.log(/^rejected 3$/);
    write("custom.wasm", await compilerArtifact("neplc"));
    await run.log(/^rejected 4$/);
    write("input.txt", update("add x 7"));
    await run.log(/^loaded 5 changed=1 loads=2$/);
    await run.frame(13);
    write("input.txt", new Uint8Array([0xc0, 0xff]));
    await run.log(/^rejected 6$/);
    await run.log(/Invalid UTF-8 in .*input\.txt/);
    write("input.txt", update("sub x 1"));
    await run.log(/^loaded 7 changed=1 loads=3$/);
    await run.frame(12);
    run.quit();
    assert.equal(await run.closed, 0);
});

import assert from "node:assert/strict";
import { test } from "node:test";
import { ExecutionWorkers, executionFiles, type PrepareFiles } from "../web/src/runtime/execution-worker.ts";
import { VFS } from "../web/src/runtime/vfs.ts";

class RecordingWorker {
    files?: Record<string, string>;
    terminated = false;
    onerror: (() => void) | null = null;
    postMessage(message: PrepareFiles) {
        assert.equal(message.type, "prepare-files");
        this.files = structuredClone(message.files);
    }
    terminate() {
        this.terminated = true;
    }
    asWorker() {
        return this as unknown as Worker;
    }
}

test("実行前の Worker はテキストを共有し、実行時の変更・削除・バイナリを復元する", () => {
    const fs = new VFS();
    for (const path of ["/a", "/b", "/c", "/d", "/empty"]) {
        fs.writeFile(path, path === "/empty" ? "" : "あ");
        fs.setReadOnly(path);
    }
    const binary = Uint8Array.of(7, 0, 1);
    fs.writeFile("/bin", binary);
    fs.setReadOnly("/bin");
    fs.writeFile("/edit", "before");
    const first = ExecutionWorkers.attach(fs);
    const second = ExecutionWorkers.attach(fs);
    const idle = new RecordingWorker();
    let created = 0;
    for (const client of [first, second]) client.prepare(() => {
        created++;
        return idle.asWorker();
    });
    assert.equal(created, 1);
    assert.deepEqual(Object.keys(idle.files!), ["/a", "/b", "/c", "/d", "/empty"]);
    first.detach();
    assert.equal(idle.terminated, false);

    fs.writeFile("/b", "い", { force: true });
    fs.writeFile("/c", Uint8Array.of(4), { force: true });
    fs.deleteFile("/d");
    binary[1] = 29;
    fs.writeFile("/edit", "after");
    fs.writeFile("/new", "新規");
    const expected = fs.serialize();
    const run = second.take(expected)!;
    assert.equal(run.worker, idle.asWorker());
    assert.equal(run.files["/a"], null);
    assert.equal(run.files["/empty"], null);
    assert.deepEqual({ ...executionFiles(structuredClone(run.files), idle.files) }, expected);
    assert.deepEqual(Object.keys(run.files), Object.keys(expected));
    assert.equal(second.take(expected), null);
    assert.equal(idle.onerror, null);
    const next = new RecordingWorker();
    second.prepare(() => next.asWorker());
    second.detach();
    assert.equal(next.terminated, true);
    assert.equal(idle.terminated, false);
});

test("別の作業領域、起動失敗、準備されていないファイルの参照を区別する", () => {
    const a = ExecutionWorkers.attach(new VFS());
    const b = ExecutionWorkers.attach(new VFS());
    const idle = new RecordingWorker();
    a.prepare(() => idle.asWorker());
    assert.equal(b.take({}), null);
    b.prepare(() => { throw new Error("failed"); });
    assert.equal(b.take({}), null);
    idle.onerror!();
    assert.equal(idle.terminated, true);
    assert.equal(a.take({}), null);
    assert.throws(() => executionFiles({ "/a": null }), /prepared file/);
    assert.throws(() => executionFiles({ "/a": null }, {}), /prepared file/);
    assert.deepEqual({ ...executionFiles({ "/a": "one" }) }, { "/a": "one" });
    a.detach();
    b.detach();
});

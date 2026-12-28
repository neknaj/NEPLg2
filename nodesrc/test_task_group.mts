import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { test } from "node:test";
import { threadId } from "node:worker_threads";
import { select, spawn } from "./task/group.mts";
import type { WasmFixture } from "./wasm_fixture.cts";

const fixture: WasmFixture = createRequire(import.meta.url)("./wasm_fixture.cts");
await fixture.ready;
const bytes = fixture.compileBytes(readFileSync("examples/task/message.nepl", "utf8"));
const limits = { threads: 2, processes: 2 };

test("起動前の実行方式の選択と権限不足", () => {
    const local = { kind: "sequential", workers: 1 };
    assert.deepEqual(select({ kind: "independent", workers: 3 }, 5, {}), local);
    assert.deepEqual(select({ kind: "independent", workers: 3 }, 5, { threads: 1 }), local);
    assert.deepEqual(select({ kind: "sequential" }, 0, limits), { kind: "sequential", workers: 0 });
    for (const kind of ["thread", "process"] as const) {
        assert.throws(() => spawn(bytes, [{}], { kind, workers: 1 }), /capacity/);
        assert.throws(() => spawn(bytes, [{}], { kind, workers: 3 }, limits), /capacity/);
        assert.throws(() => spawn(bytes, [{}], { kind, workers: 0 }, limits), /worker count/);
    }
    assert.throws(() => spawn(bytes, [{ input: [2147483648] }], { kind: "sequential" }), /integer/);
    assert.throws(() => spawn(bytes, [{ capacity: -1 }], { kind: "sequential" }), /capacity/);
});

for (const kind of ["sequential", "thread", "process"] as const) {
    test(kind + " での入出力、終了状態、結果の順序", { timeout: 30000 }, async () => {
        const input = [0, -1];
        const jobs = [
            { input, capacity: 2 },
            { input: [-2147483648, 2147483647], capacity: 2 },
            { capacity: 2 }, { input: [1, 2] },
            { input: [], inputComplete: false, capacity: 2 },
            { input: [5], capacity: 2 },
            { input: [7, 8], capacity: 1 },
            { input: [1, 2], capacity: 2, outputClosed: true },
            { input: [3, 4], capacity: 0 },
        ];
        const group = spawn(bytes, jobs, { kind, workers: 2 }, limits);
        input[0] = 123;
        assert.equal(group.placement.kind, kind);
        const complete = group.join();
        assert.equal(complete, group.join());
        const results = await complete;
        assert.deepEqual(results.map(r => r.value), [0, 0, 1, 2, 3, 4, 5, 6, 5]);
        assert.deepEqual(results.map(r => r.received), [2, 2, 0, 0, 0, 1, 2, 1, 1]);
        assert.deepEqual(results.map(r => r.messages),
            [[0,-1], [-2147483648,2147483647], [], [], [], [5], [7], [], []]);
        const pids = new Set(results.map(r => r.pid));
        const threads = new Set(results.map(r => r.thread));
        if (kind === "process") {
            assert.equal(pids.size, 2);
            assert.equal(pids.has(process.pid), false);
        } else {
            assert.deepEqual([...pids], [process.pid]);
            if (kind === "thread") {
                assert.equal(threads.size, 2);
                assert.equal(threads.has(threadId), false);
            } else assert.deepEqual([...threads], [threadId]);
        }
    });
}

test("開始前の取消と入力の欠損", { timeout: 10000 }, async () => {
    const group = spawn(bytes, [{ input: [1,2] }], { kind: "thread", workers: 1 }, limits,
        AbortSignal.abort());
    await assert.rejects(group.join(), /cancelled/);
    const empty = spawn(bytes, [], { kind: "independent", workers: 2 }, limits);
    assert.deepEqual(await empty.join(), []);
    const result = await spawn(bytes, [{ input: [1,2], capacity: 2 }],
        { kind: "independent", workers: 2 }).join();
    assert.deepEqual(result[0].messages, [1,2]);
    assert.equal(result[0].thread, threadId);
});

test("起動失敗時の全実行単位の回収", { timeout: 30000 }, async () => {
    for (const kind of ["thread", "process"] as const) {
        const group = spawn(new Uint8Array(), [{}, {}], { kind, workers: 2 }, limits);
        await assert.rejects(group.join(), /setup failed/);
    }
});

#!/usr/bin/env node
const { test }: typeof import("node:test") = require("node:test");
const { EventEmitter }: typeof import("node:events") = require("node:events");
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { runAllThreadPool, checkResultIds, waitForRunners } = require("./tests.js");

const cases = ["first", "second", "third"].map((id, index) => ({
    id, file: id, source: "", index, tags: [],
}));
type Result = { id: string; status: string; phase: string };

class WorkerStub extends EventEmitter {
    report(index: number) {
        this.emit("message", { kind: "result", index, result: { ok: true, status: "pass", phase: "run" } });
    }
    terminate() {
        setImmediate(() => this.emit("exit", 1));
    }
}

test("時間切れの後に届いた完了通知は結果を上書きしない", async () => {
    const received: Result[] = [];
    const scheduled: number[] = [];
    class LateWorker extends WorkerStub {
        postMessage({ index }: { index: number }) {
            scheduled.push(index);
            if (index === 0) {
                this.emit("message", { kind: "progress", index, progress: { phase: "compile" } });
                this.terminate = () => {
                    setImmediate(() => {
                        this.report(index);
                        this.emit("exit", 1);
                    });
                };
                return;
            }
            setImmediate(() => this.report(index));
        }
    }
    const results: Result[] = await runAllThreadPool(cases, 1, "", {
        WorkerClass: LateWorker, caseTimeoutMs: 50, onResult: (r: Result) => received.push(r),
    });
    assert.deepEqual(scheduled, [0, 1, 2]);
    assert.deepEqual(received, results);
    assert.deepEqual(results.map(r => [r.id, r.status, r.phase]), [
        ["first", "error", "compile"], ["second", "pass", "run"], ["third", "pass", "run"],
    ]);
});

test("前件の重複通知は次のテストのタイマーを解除しない", { timeout: 5000 }, async () => {
    class DuplicateWorker extends WorkerStub {
        postMessage({ index }: { index: number }) {
            if (index === 1) return;
            queueMicrotask(() => {
                this.report(index);
                this.report(index);
            });
        }
    }
    const results: Result[] = await runAllThreadPool(cases, 1, "", {
        WorkerClass: DuplicateWorker, caseTimeoutMs: 30,
    });
    assert.deepEqual(results.map(r => [r.id, r.phase]), [
        ["first", "run"], ["second", "timeout"], ["third", "run"],
    ]);
});

test("予定した各テストに対して結果がちょうど 1 件存在することを確認する", () => {
    const llvm = cases.map(c => ({ id: c.id + "::llvm" }));
    checkResultIds(cases, [...cases].reverse());
    checkResultIds(cases, llvm, "::llvm");
    assert.throws(() => checkResultIds(cases, llvm.slice(0, 2), "::llvm"), /missing.*third::llvm/);
    assert.throws(() => checkResultIds(cases, [cases[0], cases[1], cases[0]]), /duplicate.*first/);
    assert.throws(() => checkResultIds(cases, llvm), /unexpected.*first::llvm/);
});

test("一方が失敗した場合も他方の最終結果を待つ", async () => {
    let done = false;
    const pending = new Promise<void>(resolve => setImmediate(() => {
        done = true;
        resolve();
    }));
    await assert.rejects(waitForRunners([pending, Promise.reject(new Error("build failed"))]), /build failed/);
    assert.equal(done, true);
});

test("コンパイラが停止した Worker は再利用しない", async () => {
    let count = 0;
    const assignments: number[] = [];
    class TrappedWorker extends WorkerStub {
        number = ++count;
        postMessage({ index }: { index: number }) {
            assignments.push(this.number);
            setImmediate(() => {
                if (index === 0) {
                    this.emit("message", {
                        kind: "result", index,
                        result: { ok: false, status: "error", phase: "compile", compiler_trapped: true },
                    });
                    return;
                }
                this.report(index);
            });
        }
    }
    const results: Result[] = await runAllThreadPool(cases, 1, "", { WorkerClass: TrappedWorker });
    assert.deepEqual(assignments, [1, 2, 2]);
    assert.deepEqual(results.map(r => r.status), ["error", "pass", "pass"]);
});

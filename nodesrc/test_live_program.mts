import { strict as assert } from "node:assert";
import { test } from "node:test";
import {
    EditSession, RunningProgram, integerFunctionLoader, type CheckedBatch, type Frontend, type InputUnit,
} from "../web/src/runtime/live-program.ts";
import { compilerArtifact } from "./live/assets.mts";
import { Decoder, encode, type Event } from "./live/protocol.mts";

function unit(frontend: Frontend, source: string, dependencies = new Map<string, string | undefined>()): InputUnit {
    return { frontend, source, dependencies, id: "update" };
}

const valid = (n: number) => ({ ok: true, value: Uint8Array.of(n) } as const);

function signal() {
    let resolve!: () => void;
    const promise = new Promise<void>(resume => { resolve = resume; });
    return { promise, resolve };
}

test("検査中の同じ要求を共有し、完了が逆転したときは最後の入力を使用する", async () => {
    const session = new EditSession();
    const started = signal();
    const release = signal();
    const frontend: Frontend = { async check(input) {
        if (input.source === "slow") {
            started.resolve();
            await release.promise;
            return valid(1);
        }
        return valid(2);
    } };
    const slow = unit(frontend, "slow");
    const first = session.update([slow]);
    assert.equal(session.update([slow]), first);
    await started.promise;
    const second = await session.update([unit(frontend, "fast")]);
    assert.equal(second.status, "ready");
    release.resolve();
    assert.equal((await first).status, "obsolete");
    assert.equal(session.current()?.changes[0].bytes[0], 2);
    assert.deepEqual(session.counters, { checked: 2, reused: 0 });
    session.invalidate();
    assert.equal(session.current(), null);
});

test("依存先の作成、削除、内容の変更とコンパイラの交代で再検査する", async () => {
    const session = new EditSession();
    const frontend: Frontend = { check(input) {
        return input.source === "bad" ? { ok: false, diagnostic: "invalid" } : valid(1);
    } };
    const files = new Map<string, string | undefined>([["a", undefined]]);
    const a = unit(frontend, "x", files);
    const b = { ...unit(frontend, "y"), id: "draw" };
    const first = await session.update([a, b]);
    assert.equal(first.status, "ready");
    if (first.status !== "ready") return;
    first.batch.changes[0].bytes.fill(0);
    assert.equal(session.current()?.changes[0].bytes[0], 1);
    for (const source of ["1", "2", undefined]) {
        files.set("a", source);
        const edit = await session.update([a, b]);
        assert.equal(edit.status, "ready");
        if (edit.status === "ready") assert.deepEqual(edit.batch.changes.map(c => c.slot), [0]);
    }
    files.clear();
    files.set("b", undefined);
    await session.update([a, b]);
    await session.update([{ ...a, frontend: { ...frontend } }, b]);
    assert.deepEqual(session.counters, { checked: 7, reused: 5 });
    assert.equal((await session.update([a, { ...b, source: "bad" }])).status, "failed");
    assert.equal(session.current(), null);
    assert.equal((await session.update([a, a])).status, "failed");
    assert.equal((await session.update([])).status, "failed");
});

function batch(revision: number, base: number, ...values: (number | null)[]): CheckedBatch {
    return {
        revision, base, count: values.length,
        changes: values.flatMap((n, slot) => n === null ? [] : [{ slot, id: "f" + slot, bytes: Uint8Array.of(n) }]),
    };
}

test("連続した差分を復元し、呼び出し中の関数を固定する", async () => {
    const runner = new RunningProgram(async bytes => x => x + bytes[0]);
    await runner.stage(batch(1, 0, 1, 10));
    let next!: Promise<void>;
    const first = runner.frame(([a, b]) => {
        next = runner.stage(batch(2, 1, 2, null));
        assert.throws(() => runner.frame(() => 0), /already active/);
        return b(a(0));
    });
    assert.equal(first, 11);
    const third = runner.stage(batch(3, 2, null, 20));
    assert.equal(runner.frame(([a, b]) => b(a(0))), 11);
    await Promise.all([next, third]);
    assert.equal(runner.frame(([a, b]) => b(a(0))), 22);
    assert.equal(runner.loads, 4);
    runner.pending(4);
    assert.equal(runner.readyRevision, 0);
    assert.equal(runner.frame(([a, b]) => b(a(0))), 22);
    runner.reject(4, "invalid");
    await assert.rejects(runner.stage(batch(4, 3, 3, 30)), /order/);
    await assert.rejects(runner.stage(batch(2, 1, 2, 20)), /order/);
    assert.equal(runner.activeRevision, 3);
    await runner.stage(batch(5, 3, 4, null));
    assert.equal(runner.readyRevision, 5);
    runner.reject(5, "withdrawn");
    assert.equal(runner.readyRevision, 0);
    assert.equal(runner.frame(([a, b]) => b(a(0))), 22);
});

test("異なる関数、差分の欠落、読み込み失敗で更新全体を破棄する", async () => {
    const runner = new RunningProgram(async bytes => {
        if (!bytes[0]) throw new Error("invalid code");
        return x => x + bytes[0];
    });
    assert.throws(() => runner.frame(() => 0), /not ready/);
    await runner.stage(batch(1, 0, 1, 10));
    assert.equal(runner.frame(([a, b]) => b(a(0))), 11);
    await assert.rejects(runner.stage(batch(2, 1, 2, 0)), /invalid code/);
    await assert.rejects(runner.stage(batch(3, 2, null, 20)), /base/);
    const renamed = batch(4, 1, null, 15);
    renamed.changes[0].id = "wrong";
    await assert.rejects(runner.stage(renamed), /Incompatible/);
    await assert.rejects(runner.stage(batch(5, 0, 1)), /set changed/);
    assert.equal(runner.frame(([a, b]) => b(a(0))), 11);
    await runner.stage(batch(6, 0, 3, 30));
    assert.equal(runner.frame(([a, b]) => b(a(0))), 33);
});

// 外部参照を持たない恒等関数。任意で、実行するとトラップする初期化関数を加える。
function identity(type: number, start = false) {
    return Uint8Array.from([
        0, 97, 115, 109, 1, 0, 0, 0,
        1, 9, 2, 96, 1, type, 1, type, 96, 0, 0,
        3, 3, 2, 0, 1,
        7, 8, 1, 4, 109, 97, 105, 110, 0, 0,
        ...(start ? [8, 1, 1] : []),
        10, 10, 2, 4, 0, 32, 0, 11, 3, 0, 0, 11,
    ]);
}

test("関数の型と初期化関数を実行前に検査する", async () => {
    const load = integerFunctionLoader(await WebAssembly.compile(await compilerArtifact("signature")));
    const fn = await load(identity(0x7f));
    assert.equal(fn(-32), -32);
    await assert.rejects(load(identity(0x7d)), WebAssembly.LinkError);
    await assert.rejects(load(identity(0x7f, true)), /start section/);
});

test("バイナリ通信の分割と結合を任意の位置で処理し、不完全な通知を拒否する", () => {
    const events: Event[] = [
        { type: "inputs", entries: [{ path: "描画.nepl", compiler: "neplc" }] },
        { type: "pending", revision: 1 },
        { type: "ready", batch: batch(1, 0, 1, 2) },
        { type: "failed", revision: 2, diagnostic: "型の不一致" },
        { type: "ready", batch: batch(3, 1, 3, null) },
    ];
    const buffer = Buffer.concat(events.map(encode));
    for (let i = 0; i <= buffer.length; ++i) {
        const reader = new Decoder();
        assert.deepEqual([...reader.push(buffer.subarray(0, i)), ...reader.push(buffer.subarray(i))], events);
        reader.end();
    }
    const message = encode(events[2]);
    for (let i = 1; i < message.length; ++i) {
        const reader = new Decoder();
        assert.deepEqual([...reader.push(message.subarray(0, i))], []);
        assert.throws(() => reader.end(), /Incomplete/);
    }
    const failed = encode(events[3]);
    failed[failed.length - 1] = 255;
    assert.throws(() => [...new Decoder().push(failed)], TypeError);
    for (const [at, value] of [[0, 42], [4, 0xffffffff], [8, 6], [12, 0], [16, 1], [20, 0], [24, 3]]) {
        const bad = Buffer.from(message);
        bad.writeUInt32LE(value, at);
        assert.throws(() => [...new Decoder().push(bad)]);
    }
});

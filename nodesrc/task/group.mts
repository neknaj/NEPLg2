import { fork, type ChildProcess } from "node:child_process";
import { availableParallelism } from "node:os";
import { Worker, threadId } from "node:worker_threads";
import { execute, prepare, snapshot, type MessageJob, type MessageResult } from "./port.mts";
import type { Request, Response } from "./worker.mts";

// 「独立」は並列化を許す計算であり、明示したスレッドやプロセスの要求とは区別する。
export type Execution =
    | { kind: "sequential" }
    | { kind: "independent" | "thread" | "process", workers: number };

export type Limits = { threads?: number, processes?: number };
export type Placement = { kind: "sequential" | "thread" | "process", workers: number };
export type Output = MessageResult & { pid: number, thread: number };
export type Group = { placement: Placement, join: () => Promise<Output[]> };

function count(n: number, minimum: number): number {
    if (!Number.isSafeInteger(n) || n < minimum) throw new RangeError("invalid worker count");
    return n;
}

// 上限はホストが与える。専有するコアの数や物理的な同時実行は保証しない。
export function select(request: Execution, jobs: number, limits: Limits): Placement {
    count(jobs, 0);
    const local = { kind: "sequential", workers: Math.min(jobs, 1) } as const;
    if (request.kind === "sequential") return local;
    const requested = count(request.workers, 1);
    const capacity = count((request.kind === "process" ? limits.processes : limits.threads) ?? 0, 0);
    if (request.kind === "independent") {
        const workers = Math.min(requested, capacity, jobs, availableParallelism());
        return workers > 1 ? { kind: "thread", workers } : local;
    }
    if (request.kind !== "process" && request.kind !== "thread") {
        throw new TypeError("invalid task execution mode");
    }
    if (requested > capacity) throw new RangeError("insufficient " + request.kind + " capacity");
    return { kind: request.kind, workers: Math.min(requested, jobs) };
}

type Peer = { send: (request: Request) => void, terminate: () => void };

// 全員がモジュールを用意してから入力を渡す。実行中の失敗は呼び出し側へ返し、
// 二重送信を避けるため、別の実行単位で同じ仕事を自動的に再試行しない。
function concurrent(
    bytes: Uint8Array<ArrayBuffer>, jobs: MessageJob[], placement: Placement, signal?: AbortSignal,
): Promise<Output[]> {
    return new Promise((resolve, reject) => {
        const peers: Peer[] = [];
        const results = new Array<Output>(jobs.length);
        const assigned = new Map<number, number>();
        const ready = new Set<number>();
        let failure: Error | undefined;
        let active = 0;
        let completed = 0;
        const abort = () => fail(new Error("task group cancelled"));
        const finish = () => {
            if (active) return;
            signal?.removeEventListener("abort", abort);
            if (failure) reject(failure);
            else resolve(results);
        };
        function fail(error: Error) {
            if (failure) return;
            failure = error;
            for (const peer of peers) peer.terminate();
            finish();
        }
        function send(id: number, index: number) {
            if (index >= jobs.length) {
                assigned.delete(id);
                peers[id].send({ type: "stop" });
                return;
            }
            assigned.set(id, index);
            peers[id].send({ type: "run", index, job: jobs[index] });
        }
        function accept(id: number, event: Response) {
            if (failure) return;
            try {
                switch (event.type) {
                    case "ready":
                        if (ready.has(id)) throw new Error("duplicate task readiness");
                        ready.add(id);
                        if (ready.size === placement.workers) {
                            for (let i = 0; i < peers.length; ++i) send(i, i);
                        }
                        return;
                    case "result":
                        if (assigned.get(id) !== event.index) throw new Error("unexpected task result");
                        results[event.index] = { ...event.result, pid: event.pid, thread: event.thread };
                        ++completed;
                        send(id, event.index + placement.workers);
                        return;
                    case "error":
                        throw new Error("task " + (assigned.get(id) ?? "setup") + " failed: " + event.message);
                }
            } catch (err) {
                fail(err as Error);
            }
        }
        function exited(id: number, code: number | null) {
            --active;
            if (!failure && (code !== 0 || !ready.has(id) || assigned.has(id) ||
                ready.size < placement.workers || (!active && completed !== jobs.length))) {
                fail(new Error("task worker exited before completion"));
            } else finish();
        }
        signal?.addEventListener("abort", abort, { once: true });
        if (signal?.aborted) return abort();
        try {
            const url = new URL("./worker.mts", import.meta.url);
            for (let id = 0; id < placement.workers; ++id) {
                const reply = (event: Response) => accept(id, event);
                if (placement.kind === "thread") {
                    const worker = new Worker(url, { execArgv: [] });
                    ++active;
                    worker.on("message", reply).on("error", fail).once("exit", code => exited(id, code));
                    peers.push({
                        send: data => worker.postMessage(data),
                        terminate: () => { void worker.terminate(); },
                    });
                } else {
                    const child: ChildProcess = fork(url, [], {
                        execArgv: [], serialization: "advanced", stdio: ["ignore", "ignore", "ignore", "ipc"],
                    });
                    ++active;
                    child.on("message", reply).on("error", fail).once("close", code => exited(id, code));
                    peers.push({
                        send: data => { child.send(data, error => { if (error) fail(error); }); },
                        terminate: () => { if (child.exitCode === null && !child.killed) child.kill(); },
                    });
                }
                peers[id].send({ type: "prepare", bytes });
            }
        } catch (error) {
            fail(error as Error);
        }
    });
}

// 入力を開始時に確定する。完了結果は既定の入力順に返し、同じ join で再実行しない。
export function spawn(
    wasm: Uint8Array, input: readonly MessageJob[], request: Execution, limits: Limits = {},
    signal?: AbortSignal,
): Group {
    const placement = select(request, input.length, limits);
    const jobs = input.map(snapshot);
    const bytes = Uint8Array.from(wasm);
    const run = async () => {
        if (!jobs.length) return [];
        if (placement.kind !== "sequential") return concurrent(bytes, jobs, placement, signal);
        const module = prepare(bytes);
        const results: Output[] = [];
        for (const job of jobs) {
            signal?.throwIfAborted();
            results.push({ ...execute(module, job), pid: process.pid, thread: threadId });
        }
        return results;
    };
    const completion = Promise.resolve().then(run);
    return { placement: { ...placement }, join: () => completion };
}

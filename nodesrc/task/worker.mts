import { parentPort, threadId } from "node:worker_threads";
import { execute, prepare, type MessageJob, type MessageResult } from "./port.mts";

export type Request =
    | { type: "prepare", bytes: Uint8Array<ArrayBuffer> }
    | { type: "run", index: number, job: MessageJob }
    | { type: "stop" };

export type Response =
    | { type: "ready" }
    | { type: "result", index: number, result: MessageResult, pid: number, thread: number }
    | { type: "error", message: string };

let module: WebAssembly.Module | undefined;

function reply(event: Response) {
    if (parentPort) parentPort.postMessage(event);
    else process.send!(event);
}

function accept(request: Request) {
    try {
        switch (request.type) {
            case "prepare":
                if (module) throw new Error("task module supplied twice");
                module = prepare(request.bytes);
                reply({ type: "ready" });
                return;
            case "run": {
                if (!module) throw new Error("task module is missing");
                const result = execute(module, request.job);
                reply({ type: "result", index: request.index, result, pid: process.pid, thread: threadId });
                return;
            }
            case "stop":
                if (parentPort) parentPort.close();
                else if (process.connected) process.disconnect!();
                return;
        }
    } catch (error) {
        reply({ type: "error", message: error instanceof Error ? error.message : String(error) });
    }
}

if (parentPort) parentPort.on("message", accept);
else if (process.send) process.on("message", accept);
else throw new Error("this module requires a task host");

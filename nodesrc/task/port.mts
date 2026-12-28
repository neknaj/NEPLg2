// 一つの仕事に有限個のメッセージを渡す。端点と線形メモリは仕事の間で共有しない。
export type MessageJob = {
    input?: readonly number[];
    capacity?: number;
    inputComplete?: boolean;
    outputClosed?: boolean;
};

export type MessageResult = {
    value: number;
    received: number;
    messages: number[];
};

export function snapshot(job: MessageJob): MessageJob {
    if (job.capacity !== undefined &&
        (!Number.isSafeInteger(job.capacity) || job.capacity < 0 || job.capacity > 0x7fffffff)) {
        throw new RangeError("invalid message capacity");
    }
    const input = job.input && Array.from(job.input);
    for (const value of input ?? []) {
        if (!Number.isInteger(value) || (value | 0) !== value) {
            throw new RangeError("a message must be a signed 32-bit integer");
        }
    }
    return { input, capacity: job.capacity, inputComplete: job.inputComplete, outputClosed: job.outputClosed };
}

export function prepare(bytes: Uint8Array<ArrayBuffer>): WebAssembly.Module {
    const module = new WebAssembly.Module(bytes);
    for (const item of WebAssembly.Module.imports(module)) {
        const accepted = item.module === "nepl_task" &&
            ["open", "receive", "send", "close"].includes(item.name);
        const wasiExit = item.module === "wasi_snapshot_preview1" && item.name === "proc_exit";
        if (item.kind !== "function" || !(accepted || wasiExit)) {
            throw new TypeError("unsupported task import " + item.module + "." + item.name);
        }
    }
    if (!WebAssembly.Module.exports(module).some(e => e.name === "main" && e.kind === "function")) {
        throw new TypeError("the task must export main");
    }
    return module;
}

export function execute(module: WebAssembly.Module, job: MessageJob): MessageResult {
    const messages: number[] = [];
    let received = 0;
    const state = [job.input === undefined ? "absent" : "available",
        job.capacity === undefined ? "absent" : "available"];
    const check = (side: number) => {
        if (state[side] !== "open") throw new Error("task port is not open");
    };
    const imports = {
        open(side: number) {
            if (state[side] !== "available") return 0;
            state[side] = "open";
            return 1;
        },
        receive() {
            check(0);
            if (received === job.input!.length) return (job.inputComplete === false ? 1n : 2n) << 32n;
            return BigInt.asUintN(32, BigInt(job.input![received++]));
        },
        send(message: number) {
            check(1);
            if (job.outputClosed) return 2;
            if (messages.length >= job.capacity!) return 1;
            messages.push(message);
            return 0;
        },
        close(side: number) {
            check(side);
            state[side] = "closed";
            return 0;
        },
    };
    // WASI の _start は使わず、main 自身が返した整数を結果として送る。
    const instance = new WebAssembly.Instance(module, {
        nepl_task: imports,
        wasi_snapshot_preview1: { proc_exit(code: number) {
            throw new Error("unexpected task exit " + code);
        } },
    });
    const value = (instance.exports.main as () => number)();
    if (!Number.isInteger(value) || (value | 0) !== value) throw new Error("main must return i32");
    if (state.includes("open")) throw new Error("the task left a port open");
    return { value, received, messages };
}

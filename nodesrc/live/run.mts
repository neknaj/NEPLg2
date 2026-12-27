import { createConnection, type Socket } from "node:net";
import { createInterface, type Interface } from "node:readline";
import {
    EditSession, RunningProgram, type CheckedBatch,
} from "../../web/src/runtime/live-program.ts";
import { signatureLoader } from "./assets.mts";
import { FileInputs, inputFiles, virtualPath, type UnitFile } from "./inputs.mts";
import { Decoder, type Event } from "./protocol.mts";
import { endpoint } from "./watch.mts";

export type RunOptions = {
    paths: string[];
    compiler?: string;
    args: string[];
    value?: number;
    interactive: boolean;
    frames: number;
    interval: number;
    verbose: boolean;
};

export async function checkOnce(entries: UnitFile[], verbose: boolean) {
    const input = new FileInputs(entries);
    await input.initialize();
    const session = new EditSession();
    for (;;) {
        const result = await session.update(input.read());
        if (!input.unchanged()) continue;
        if (result.status === "failed") throw new Error(result.diagnostic);
        if (result.status === "ready") {
            if (verbose) console.error(`local checked=${session.counters.checked} reused=${session.counters.reused}`);
            return result.batch;
        }
    }
}

// WASI のコマンドは標準入出力と終了コードを継承する。core のエントリにはホスト関数を渡さない。
async function runCommand(bytes: Uint8Array<ArrayBuffer>, args: string[]) {
    const module = await WebAssembly.compile(bytes);
    const imports = WebAssembly.Module.imports(module);
    if (imports.some(i => i.module === "wasi_snapshot_preview1")) {
        const { WASI } = await import("node:wasi");
        const wasi = new WASI({ version: "preview1", args, returnOnExit: true });
        const instance = new WebAssembly.Instance(module, { wasi_snapshot_preview1: wasi.wasiImport });
        return wasi.start(instance);
    }
    const { main } = new WebAssembly.Instance(module).exports;
    if (typeof main !== "function" || main.length !== 0) {
        throw new Error("Expected a command with a zero-argument main. Use --compiler selfhost for an i32 function.");
    }
    return Number(main() ?? 0);
}

export function checkInputs(entries: UnitFile[], options: RunOptions) {
    const expected = inputFiles(options.paths.length ? options.paths : entries.map(file => file.path), options.compiler);
    if (expected.length !== entries.length || expected.some((file, i) =>
        file.path !== entries[i].path || (options.compiler !== undefined && file.compiler !== entries[i].compiler))) {
        throw new Error("The watcher is checking a different program. Specify the same inputs in the same order.");
    }
    if (entries[0].compiler === "rust") {
        if (entries.length !== 1 || options.interactive || options.frames !== 1 || options.value !== undefined) {
            throw new Error("Use --compiler selfhost for repeated calls to a function with an i32 argument.");
        }
    } else if (options.args.length) {
        throw new Error("Use --value to pass an i32 argument to the function.");
    }
}

export function checkBatch(batch: CheckedBatch, entries: UnitFile[]) {
    if (batch.count !== entries.length || batch.changes.some(change =>
        !entries[change.slot] || change.id !== virtualPath(entries[change.slot].path))) {
        throw new Error("The received code does not match the requested program.");
    }
}

function execute(options: RunOptions, socket?: Socket, initial?: { entries: UnitFile[]; batch: CheckedBatch }) {
    return new Promise<number>((resolve, reject) => {
        let entries: UnitFile[] | undefined;
        let runner: RunningProgram | undefined;
        let preparation: Promise<RunningProgram> | undefined;
        let latest = 0;
        let started = false;
        let done = false;
        let timer: ReturnType<typeof setTimeout> | undefined;
        let lines: Interface | undefined;
        let state = options.value ?? 0;
        let remaining = options.frames;

        function finish(code: number, error?: unknown) {
            if (done) return;
            done = true;
            clearTimeout(timer);
            socket?.destroy();
            lines?.close();
            if (lines) process.stdin.pause();
            if (error !== undefined) reject(error);
            else resolve(code);
        }

        function fail(error: unknown) {
            finish(1, error);
        }

        // 状態は更新関数の戻り値で置き換える。後続の関数は表示値だけを変換する。
        function frame() {
            if (done || !runner) return;
            try {
                const output = runner.frame(([update, ...views]) => {
                    state = update(state);
                    return views.reduce((value, view) => view(value), state);
                });
                console.log(output);
                if (options.interactive) return;
                if (--remaining === 0) finish(0);
                else timer = setTimeout(frame, options.interval);
            } catch (error) {
                fail(error);
            }
        }

        function start() {
            started = true;
            if (options.interactive) {
                lines = createInterface({ input: process.stdin, terminal: false });
                lines.on("line", line => {
                    if (line === "quit") finish(0);
                    else if (line === "" || line === "run") frame();
                    else console.error("Use run to advance one frame or quit to exit.");
                });
                lines.on("close", () => finish(0));
            } else frame();
        }

        function rejected(revision: number, diagnostic: string) {
            if (revision !== latest || done) return;
            runner?.reject(revision, diagnostic);
            if (!started) fail(new Error(diagnostic));
            else console.error(`rejected ${revision}\n${diagnostic}`);
        }

        async function stage(batch: CheckedBatch) {
            if (!entries) throw new Error("Missing compiler inputs.");
            checkBatch(batch, entries);
            if (entries[0].compiler === "rust") {
                if (batch.base !== 0 || batch.changes.length !== 1) throw new Error("Expected a complete command.");
                socket?.destroy();
                started = true;
                finish(await runCommand(batch.changes[0].bytes, [entries[0].path, ...options.args]));
                return;
            }
            preparation ??= signatureLoader().then(load => new RunningProgram(load));
            const program = runner = await preparation;
            if (done) return;
            await program.stage(batch);
            if (batch.revision !== latest || done) return;
            if (options.verbose || options.interactive) {
                console.error(`loaded ${batch.revision} changed=${batch.changes.length} loads=${program.loads}`);
            }
            if (!started) start();
        }

        function receive(event: Event) {
            if (done) return;
            if (event.type === "inputs") {
                if (entries) throw new Error("Unexpected second input list.");
                checkInputs(event.entries, options);
                entries = event.entries;
                return;
            }
            if (!entries) throw new Error("Missing compiler inputs.");
            const revision = event.type === "ready" ? event.batch.revision : event.revision;
            if (revision < latest) throw new Error("Out-of-order compiler message.");
            latest = revision;
            if (event.type === "pending") runner?.pending(revision);
            else if (event.type === "failed") rejected(revision, event.diagnostic);
            else void stage(event.batch).catch(error => rejected(revision, String(error)));
        }

        if (initial) {
            receive({ type: "inputs", entries: initial.entries });
            receive({ type: "ready", batch: initial.batch });
        } else if (socket) {
            const decoder = new Decoder();
            socket.on("data", data => {
                try {
                    if (typeof data === "string") throw new Error("Expected a binary compiler message.");
                    for (const event of decoder.push(data)) receive(event);
                } catch (error) { fail(error); }
            });
            socket.on("error", fail);
            socket.on("end", () => {
                try {
                    decoder.end();
                    if (!started) throw new Error("Watcher closed before the program was ready.");
                    if (!done) console.error("Watcher closed. Continuing with the active revision.");
                } catch (error) { fail(error); }
            });
        }
    });
}

export async function openProgram(options: RunOptions): Promise<{
    socket?: Socket;
    initial?: { entries: UnitFile[]; batch: CheckedBatch };
}> {
    const socket = createConnection(endpoint());
    const connected = await new Promise<boolean>((resolve, reject) => {
        function onError(error: NodeJS.ErrnoException) {
            if (error.code === "ENOENT" || error.code === "ECONNREFUSED") resolve(false);
            else reject(error);
        }
        socket.once("error", onError);
        socket.once("connect", () => {
            socket.off("error", onError);
            resolve(true);
        });
    });
    if (connected) return { socket };
    const paths = options.paths.length ? options.paths : ["main.nepl"];
    const entries = inputFiles(paths, options.compiler);
    checkInputs(entries, options);
    const batch = await checkOnce(entries, options.verbose);
    return { initial: { entries, batch } };
}

export async function jit(options: RunOptions) {
    const { socket, initial } = await openProgram(options);
    return execute(options, socket, initial);
}

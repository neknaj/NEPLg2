const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const path: typeof import("node:path") = require("node:path");
const { pathToFileURL }: typeof import("node:url") = require("node:url");

function built(name: string) {
    return import(pathToFileURL(path.join(__dirname, "../web/dist_ts", name + ".js")).href);
}

test("stdin transfers one outstanding chunk at a time, across a UTF-8 boundary and EOF", async () => {
    const { TerminalInput } = await built("terminal/stdin");
    const stdin = new TerminalInput(3);
    const size = new Int32Array(stdin.buffer, 0, 1);
    const data = new Uint8Array(stdin.buffer, 4);
    const read = () => {
        stdin.request();
        const n = Atomics.load(size, 0);
        const output = n < 0 ? null : data.slice(0, n);
        Atomics.store(size, 0, 0);
        return output;
    };
    stdin.enqueue("Aあ\n");
    stdin.enqueue("B\n");
    stdin.enqueue(null);
    assert.equal(Atomics.load(size, 0), 0);
    assert.equal(Buffer.concat([read()!, read()!]).toString(), "Aあ\n");
    assert.equal(Buffer.from(read()!).toString(), "B\n");
    assert.equal(read(), null);
    stdin.request();
    stdin.enqueue("1");
    stdin.enqueue("2");
    assert.equal(data[0], 49);
    Atomics.store(size, 0, 0);
    assert.equal(data[0], 49);
    assert.equal(read()![0], 50);
});

test("plain output does not wait for LF and preserves CR, blank lines and incomplete final lines", async () => {
    const { GuiWebStdoutProtocolParser } = await built("gui-preview/stdout-protocol");
    const parser = new GuiWebStdoutProtocolParser();
    const input = ["入力: ", "step 1\r", "step 2\r", "\n\n", "last"];
    const emitted = input.flatMap(part => parser.pushText(part));
    assert.equal(emitted[0].text, input[0]);
    assert.equal(emitted.map(e => e.text).join(""), input.join(""));
    assert.deepEqual(parser.flush(), []);
    assert.deepEqual(parser.pushText("\nN"), [{ kind: "text", text: "\n" }]);
    assert.deepEqual(parser.beforeInput(), [{ kind: "text", text: "N" }]);
    assert.deepEqual(parser.pushText("EPLG2_GUI_FRAME_END\n"), [{ kind: "text", text: "EPLG2_GUI_FRAME_END\n" }]);
});

test("a frame split at every possible offset never appears as terminal text", async () => {
    const { GuiWebStdoutProtocolParser } = await built("gui-preview/stdout-protocol");
    const frame = "NEPLG2_GUI_FRAME_BEGIN 7 22 33 Window\r\nNEPLG2_GUI_FRAME_END\r\n";
    for (let i = 0; i <= frame.length; i++) {
        const parser = new GuiWebStdoutProtocolParser();
        const events = [...parser.pushText(frame.slice(0, i)), ...parser.pushText(frame.slice(i)), ...parser.flush()];
        assert.deepEqual(events.map(e => e.kind), ["frame"], "split " + i);
        assert.equal(events[0].frame.windowId, 7);
    }
});

test("split UTF-8 is decoded per descriptor and incomplete bytes are flushed once", async () => {
    const { Shell } = await built("terminal/shell");
    let output = "";
    const terminal = { print() {}, write(text: string) { output += text; } };
    const shell = new Shell(terminal, null);
    shell.vfs.writeFile("io.wasm", new Uint8Array([0]));
    const worker = {
        onmessage: null as null | ((event: { data: unknown }) => void),
        terminate() {},
        postMessage() {
            const put = (fd: number, data: Uint8Array) => worker.onmessage!({ data: { type: "stdout", fd, data } });
            const [a, b] = ["あ", "🦀"].map(s => new TextEncoder().encode(s));
            put(1, a.slice(0, 1));
            for (const byte of b) put(2, Uint8Array.of(byte));
            for (const byte of a.slice(1)) put(1, Uint8Array.of(byte));
            put(1, Uint8Array.of(0xe3));
            worker.onmessage!({ data: { type: "exit", code: 0 } });
        }
    };
    shell.createWorker = () => worker;
    try {
        await shell.executeLine("wasmi io.wasm");
        assert.equal(output, "🦀あ\uFFFD");
    } finally {
        shell.dispose();
    }
});

test("editing advances by grapheme clusters and preserves the draft after history navigation", async () => {
    const { InputLine } = await built("terminal/input-line");
    const line = new InputLine();
    line.insert("👩‍🔧e\u0301処理");
    line.home();
    line.right();
    assert.equal(line.prefix, "👩‍🔧");
    line.delete();
    assert.equal(line.text, "👩‍🔧処理");
    line.backspace();
    assert.equal(line.text, "処理");
    line.left();
    line.backspace();
    assert.equal(line.prefix, "");
    line.insert("未");
    line.end();
    line.delete();
    const history = ["echo 1", "echo 2"];
    line.recall(history, -1);
    assert.equal(line.text, "echo 2");
    line.recall(history, -1);
    assert.equal(line.text, "echo 1");
    line.recall(history, 1);
    line.recall(history, 1);
    assert.equal(line.take(), "未処理");
    assert.equal(line.text, "");
    line.recall(history, 1);
    assert.equal(line.cursor, 0);
});

test("an execution preflight error prevents worker creation", async () => {
    const { Shell } = await built("terminal/shell");
    const lines: string[] = [];
    const terminal = { print(s: string) { lines.push(s); } };
    let attempts = 0;
    const shell = new Shell(terminal, null, { beforeWasmExecution: async () => "font unavailable" });
    shell.vfs.writeFile("io.wasm", Uint8Array.of(0));
    shell.createWorker = () => { attempts++; throw new Error("invalid worker"); };
    try {
        await shell.executeLine("wasmi io.wasm");
        assert.equal(lines.at(-1), "Execution Failed: font unavailable");
        assert.equal(attempts, 0);
    } finally {
        shell.dispose();
    }
});

test("interrupting an active program releases the worker and reports a single cancellation", async () => {
    const { Shell } = await built("terminal/shell");
    const lines: string[] = [];
    let stopped = 0;
    const terminal = {
        print(s: string) { lines.push(s); },
        printError(s: string) { lines.push(s); },
        write(s: string) { lines.push(s); },
    };
    const shell = new Shell(terminal, null);
    shell.vfs.writeFile("wait.wasm", Uint8Array.of(0));
    const worker = {
        terminate() { stopped++; },
        postMessage() { queueMicrotask(() => shell.interrupt()); },
    };
    shell.createWorker = () => worker;
    try {
        await shell.executeLine("wasmi wait.wasm");
        assert.equal(stopped, 1);
        assert.equal(shell.isRunning, false);
        assert.deepEqual(lines.map(line => line.trim()), ["Executing wait.wasm ...", "Process interrupted."]);
    } finally {
        shell.dispose();
    }
});

test("interruption while waiting for GUI resources never launches a stale program", async () => {
    const { Shell } = await built("terminal/shell");
    let ready!: (msg: string | null) => void;
    let attempts = 0;
    const preflight = new Promise<string | null>(resolve => { ready = resolve; });
    const shell = new Shell({ print() {} }, null, { beforeWasmExecution: () => preflight });
    shell.vfs.writeFile("wait.wasm", Uint8Array.of(0));
    shell.createWorker = () => { attempts++; throw new Error("unexpected worker"); };
    try {
        const command = shell.executeLine("wasmi wait.wasm");
        assert.equal(shell.isRunning, true);
        shell.interrupt({ report: false });
        ready(null);
        await command;
        assert.equal(attempts, 0);
        assert.equal(shell.isRunning, false);
    } finally {
        shell.dispose();
    }
});

test("Stop during editor preparation never compiles, writes or starts the old program", async () => {
    const { Shell } = await built("terminal/shell");
    const { trackPreparation } = await built("runtime/prepared-run");
    const compiler = { moduleUrl: "compiler.js", wasmUrl: "compiler.wasm" };
    const shell = new Shell({ print() {} }, null);
    shell.resolveCompilerAssetUrls = () => compiler;
    shell.vfs.writeFile("/wait.nepl", "source");
    const request = {
        path: "/wait.nepl", text: "source", compiler, vfsSnapshot: shell.vfs.serializeForCompile(),
    };
    let finish!: (message: unknown) => void;
    const analysis = new Promise(resolve => { finish = resolve; });
    trackPreparation(shell.vfs, request, analysis);
    let calls = 0;
    shell.runWorkerProcess = async () => { calls++; };
    try {
        const command = shell.executeLine("neplg2 run -i /wait.nepl");
        assert.equal(shell.isRunning, true);
        shell.interrupt({ report: false });
        const wasm = Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0);
        finish({ prepared: { wasm, module: new WebAssembly.Module(wasm) } });
        await command;
        assert.equal(calls, 0);
        assert.equal(shell.vfs.exists("/out.wasm"), false);
        assert.equal(shell.isRunning, false);
    } finally {
        shell.dispose();
    }
});

test("wasmi sends the runtime files mounted during preflight", async () => {
    const { Shell } = await built("terminal/shell");
    let ready!: (msg: null) => void;
    const preflight = new Promise<null>(resolve => { ready = resolve; });
    const shell = new Shell({ print() {} }, null, { beforeWasmExecution: () => preflight });
    shell.vfs.writeFile("wait.wasm", Uint8Array.of(0));
    let received: Uint8Array | undefined;
    shell.createWorker = () => ({
        onmessage: null as null | ((e: { data: unknown }) => void),
        terminate() {},
        postMessage(message: { type: string; vfsData: Record<string, Uint8Array> }) {
            if (message.type !== "run-wasm") return;
            received = message.vfsData["/fonts/fixture.ttf"];
            this.onmessage!({ data: { type: "exit", code: 0 } });
        },
    });
    try {
        const command = shell.executeLine("wasmi wait.wasm");
        shell.vfs.writeFile("/fonts/fixture.ttf", Uint8Array.of(1, 2, 3));
        ready(null);
        await command;
        assert.deepEqual(received, Uint8Array.of(1, 2, 3));
    } finally {
        shell.dispose();
    }
});

test("reusing a GUI window number after Stop ignores late output, exit and error events", async () => {
    const { Shell } = await built("terminal/shell");
    const bridge = await built("gui-preview/runtime-bridge");
    const input = await built("gui-preview/input-bridge");
    const queue = await built("gui-preview/shared-event-queue");
    const history: string[] = [];
    const presenter = {
        presentHostFrame(frame: { windowId: number }) {
            history.push("open " + frame.windowId);
            return { kind: "ok", value: "window" };
        },
        closeHostFrameWindow(id: number) {
            history.push("close " + id);
            return { kind: "ok", value: "window" };
        },
    };
    bridge.registerGuiWebRuntimePresenter(presenter);
    const shell = new Shell({ print() {}, write(text: string) { history.push(text); } }, null);
    shell.vfs.writeFile("wait.wasm", Uint8Array.of(0));
    type Send = (message: unknown) => void;
    let launched!: (callbacks: { send: Send; fail: () => void }) => void;
    shell.createWorker = () => ({
        onmessage: null as null | ((e: { data: unknown }) => void),
        onerror: null as null | ((e: { message: string }) => void),
        terminate() {},
        postMessage(message: { type: string }) {
            if (message.type !== "run-wasm") return;
            const receive = this.onmessage!;
            const error = this.onerror!;
            const send: Send = data => receive({ data });
            const frame = "NEPLG2_GUI_FRAME_BEGIN 7 22 33 Window\nNEPLG2_GUI_FRAME_END\n";
            send({ type: "stdout", fd: 1, data: new TextEncoder().encode(frame) });
            launched({ send, fail: () => error({ message: "late" }) });
        },
    });
    const start = async () => {
        const ready = new Promise<{ send: Send; fail: () => void }>(resolve => { launched = resolve; });
        const command = shell.executeLine("wasmi wait.wasm");
        return { ...(await ready), command };
    };
    try {
        const first = await start();
        shell.interrupt({ report: false });
        await first.command;
        const second = await start();
        first.send({ type: "stdout", fd: 1, data: new TextEncoder().encode("late") });
        first.send({ type: "exit", code: 0 });
        first.fail();
        assert.equal(shell.isRunning, true);
        assert.deepEqual(history, ["open 7", "close 7", "open 7"]);
        const animate = "NEPLG2_GUI_ANIMATE_MS 7 1 60000\n";
        second.send({ type: "stdout", fd: 1, data: new TextEncoder().encode(animate) });
        assert.equal(shell.guiRuntimeTimers.size, 1);
        input.queueGuiWebInputEvent({
            kind: "window", windowId: 7, windowKind: "close-requested", size: { width: 22, height: 33 },
        });
        assert.deepEqual(queue.takeGuiWebSharedInputEvent(shell.ensureGuiInputBuffer()), {
            kind: "event",
            event: { kind: "window", windowId: 7, windowKind: "close-requested", width: 22, height: 33 },
        });
        assert.equal(shell.isRunning, true, "NEPL must be able to release its own resources");
        second.send({ type: "exit", code: 0 });
        await second.command;
        assert.equal(shell.guiRuntimeTimers.size, 0);
        assert.deepEqual(history, ["open 7", "close 7", "open 7", "close 7"]);
    } finally {
        shell.dispose();
        input.resetGuiWebInputEvents();
        bridge.clearGuiWebRuntimePresenter(presenter);
    }
});

test("two terminals using window 7 keep their frames, input and cleanup separate", async () => {
    const { Shell } = await built("terminal/shell");
    const runtime = await built("gui-preview/runtime-bridge");
    const input = await built("gui-preview/input-bridge");
    const queue = await built("gui-preview/shared-event-queue");
    const video = await built("gui-preview/video-memory-host-abi");
    const opened: number[] = [];
    const closed: number[] = [];
    const record = ({ windowId }: { windowId: number }) => {
        opened.push(windowId);
        return { kind: "ok", value: String(windowId) };
    };
    const presenter = {
        presentHostFrame: record,
        presentVideoMemorySurface: record,
        closeHostFrameWindow(id: number) {
            closed.push(id);
            return { kind: "ok", value: String(id) };
        },
    };
    runtime.registerGuiWebRuntimePresenter(presenter);
    const left = new Shell({}, null);
    const right = new Shell({}, null);
    const frame = { kind: "frame", frame: { windowId: 7, title: "Fixture", width: 22, height: 33, commands: [] } };
    try {
        left.guiRuntimeInputActive = true;
        right.guiRuntimeInputActive = true;
        left.handleGuiStdoutProtocolEvents([frame]);
        const ack = video.createGuiVideoMemoryHostAckBuffer().value;
        right.handleGuiVideoMemoryPresentMessage({
            windowId: 7, title: "Fixture", buffer: new SharedArrayBuffer(8), ack,
        });
        assert.equal(video.waitGuiVideoMemoryHostAck(ack, 0), video.GUI_VIDEO_MEMORY_HOST_STATUS_OK);
        right.handleGuiStdoutProtocolEvents([frame]);
        assert.equal(opened[0], 7);
        assert.notEqual(opened[1], opened[0]);
        assert.equal(opened[2], opened[1]);

        input.queueGuiWebInputEvent({
            kind: "action", windowId: opened[1], actionId: 19, point: { x: 3, y: 2 },
        });
        assert.equal(queue.takeGuiWebSharedInputEvent(left.ensureGuiInputBuffer()).kind, "empty");
        const received = queue.takeGuiWebSharedInputEvent(right.ensureGuiInputBuffer());
        assert.equal(received.kind, "event");
        assert.equal(received.event.windowId, 7);
        assert.equal(received.event.actionId, 19);

        input.queueGuiWebInputEvent({
            kind: "window", windowId: opened[0], windowKind: "close-requested", size: { width: 22, height: 33 },
        });
        assert.equal(queue.takeGuiWebSharedInputEvent(right.ensureGuiInputBuffer()).kind, "empty");
        assert.deepEqual(queue.takeGuiWebSharedInputEvent(left.ensureGuiInputBuffer()), {
            kind: "event",
            event: { kind: "window", windowId: 7, windowKind: "close-requested", width: 22, height: 33 },
        });
        left.dispose();
        assert.deepEqual(closed, [7]);
        right.handleGuiStdoutProtocolEvents([frame]);
        assert.equal(opened[3], opened[1]);
        right.dispose();
        assert.deepEqual(closed, [7, opened[1]]);
    } finally {
        left.dispose();
        right.dispose();
        input.resetGuiWebInputEvents();
        runtime.clearGuiWebRuntimePresenter(presenter);
    }
});

async function compilationFixture() {
    const { Shell } = await built("terminal/shell");
    const { VFS } = await built("runtime/vfs");
    const vfs = new VFS();
    const binary = (value: number) => Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0, 0, 2, 0, value);
    const outputs = new Map<string, [number, number][]>();
    const launch = (name: string) => {
        const lines: string[] = [];
        const runs: [number, number][] = [];
        const shell = new Shell({ print(text: string) { lines.push(text); } }, vfs);
        outputs.set(name, runs);
        shell.env.set("TERMINAL", name);
        shell.resolveCompilerAssetUrls = () => ({ moduleUrl: "compiler.js", wasmUrl: "compiler.wasm" });
        let send!: (data: unknown) => void;
        shell.createWorker = () => ({
            onmessage: null as null | ((e: { data: unknown }) => void),
            terminate() {},
            postMessage(message: { type: string; env: Record<string, string>; bin: Uint8Array; vfsData: Record<string, Uint8Array> }) {
                if (message.type === "execute-neplg2") {
                    const receive = this.onmessage!;
                    send = data => receive({ data });
                } else if (message.type === "run-wasm") {
                    outputs.get(message.env.TERMINAL)!.push([message.bin.at(-1)!, message.vfsData["/out.wasm"].at(-1)!]);
                    this.onmessage!({ data: { type: "exit", code: 0 } });
                }
            },
        });
        vfs.writeFile("/" + name + ".nepl", name);
        const command = shell.executeLine("neplg2 run -i /" + name + ".nepl");
        return {
            shell, command, lines, runs,
            result: (value: number) => send({ type: "compile_result", outputs: { wasm: binary(value) } }),
            exit: () => send({ type: "exit", code: 0 }),
        };
    };
    return { vfs, binary, launch };
}

test("concurrent terminals execute their own compilation result when both write out.wasm", async () => {
    const { vfs, binary, launch } = await compilationFixture();
    const left = launch("left");
    const right = launch("right");
    try {
        left.result(3);
        right.result(7);
        left.exit();
        right.exit();
        await Promise.all([left.command, right.command]);
        assert.deepEqual(left.runs, [[3, 3]]);
        assert.deepEqual(right.runs, [[7, 7]]);
        assert.deepEqual(vfs.readFile("/out.wasm"), binary(7));
    } finally {
        left.shell.dispose();
        right.shell.dispose();
    }
});

for (const name of ["missing", "readonly"]) {
    test("never start an old executable when output is " + name, async () => {
        const { vfs, binary, launch } = await compilationFixture();
        vfs.writeFile("/out.wasm", binary(1));
        if (name === "readonly") vfs.setReadOnly("/out.wasm");
        const current = launch(name);
        try {
            if (name === "readonly") current.result(2);
            current.exit();
            await current.command;
            assert.match(current.lines.at(-1)!, name === "readonly" ? /read-only/ : /runnable wasm binary/);
            assert.deepEqual(current.runs, []);
            assert.deepEqual(vfs.readFile("/out.wasm"), binary(1));
            assert.equal(current.shell.isRunning, false);
        } finally {
            current.shell.dispose();
        }
    });
}

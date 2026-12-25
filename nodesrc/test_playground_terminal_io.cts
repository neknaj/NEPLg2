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

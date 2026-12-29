// Trunk が生成した Playground を、GitHub Pages と同じサブディレクトリから開く。
import type { Browser, Page } from "playwright-core";

const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { chromium }: typeof import("playwright-core") = require("playwright-core");

const { serve, openPlayground }: import("./playground_fixture.cts").PlaygroundFixture = require("./playground_fixture.cts");

// tmux 3.4 で 12 桁 5 行の端末を作成し、stty -echo opost onlcr の下で printf %s に出力を渡した。
// capture-pane -p の各行と display-message -p '#{cursor_x},#{cursor_y}' の結果を記す。
const cases: [string, string, string[], number, number][] = [
    ["overwrite", "ready 100%\rgo", ["goady 100%"], 2, 0],
    ["erase", "step 1/9\rnext\x1b[K", ["next"], 4, 0],
    ["backspace", "abc\bX", ["abX"], 3, 0],
    ["tab", "a\tB", ["a       B"], 9, 0],
    ["linefeed", "A\nB", ["A", "B"], 1, 1],
    ["wrap", "123456789ABCx", ["123456789ABC", "x"], 1, 1],
    ["wide", "あいうZ\r漢", ["漢いうZ"], 2, 0],
    ["combine", "é𠮷X\b!", ["é𠮷!"], 4, 0],
    ["relative", "line1\nline2\x1b[1A\rOK\x1b[K", ["OK", "line2"], 2, 0],
    ["alternate", "before\x1b[?1049h\x1b[2J\x1b[Happ\x1b[?1049l!", ["before!"], 7, 0],
    ["cursor", "ab\x1b[5GC\x1b[2D*", ["ab *C"], 4, 0],
    ["scroll", "#1\n#2\n#3\n#4\n#5\n#6", ["#2", "#3", "#4", "#5", "#6"], 2, 4],
];

async function compareTerminal(page: Page) {
    for (const [name, data, lines, x, y] of cases) {
        const result = await page.evaluate(async (output) => {
            const term = window.playgroundScreen;
            term.reset();
            term.resize(12, 5);
            await new Promise<void>(resolve => term.write(output, resolve));
            const buffer = term.buffer.active;
            const visible = Array.from({ length: 5 }, (_, i) =>
                buffer.getLine(buffer.baseY + i)!.translateToString(true));
            return { visible, x: buffer.cursorX, y: buffer.cursorY };
        }, data);
        assert.deepEqual(result, { visible: [...lines, ...Array(5 - lines.length).fill("")], x, y }, name);
    }
}

async function terminalText(page: Page) {
    return page.evaluate(async () => {
        const term = window.playgroundScreen;
        await new Promise<void>(resolve => term.write("", resolve));
        const b = term.buffer.active;
        let text = "";
        for (let i = 0; i <= b.baseY + b.cursorY; i++) {
            const line = b.getLine(i)!;
            text += (i && !line.isWrapped ? "\n" : "") + line.translateToString(true);
        }
        return text.trimEnd();
    });
}

async function editCommand(page: Page) {
    const keys = page.keyboard;
    await keys.insertText("echo 👩‍🔧e\u0301済み");
    for (const key of ["ArrowLeft", "ArrowLeft", "Backspace", "Backspace"]) await keys.press(key);
    await keys.insertText("処理");
    await keys.press("Enter");
    assert.match(await terminalText(page), /echo 処理済み\n処理済み\n/);
    await keys.insertText("draft");
    await keys.press("ArrowUp");
    assert.match(await terminalText(page), /echo 処理済み$/);
    await keys.press("ArrowDown");
    assert.match(await terminalText(page), /draft$/);
    await keys.press("Control+c");
    await keys.press("Control+l");

    const data = "あ".repeat(47);
    await keys.insertText("echo " + data + "abc");
    await keys.press("ArrowLeft");
    const width = await page.evaluate(() => window.playgroundScreen.cols);
    await page.setViewportSize({ width: 628, height: 815 });
    await page.waitForFunction(old => window.playgroundScreen.cols < old, width);
    assert.ok((await terminalText(page)).endsWith(data + "abc"));
    await keys.press("Backspace");
    await keys.insertText("X");
    await keys.press("Enter");
    const text = await terminalText(page);
    assert.ok(text.startsWith("[nepl][/]> echo " + data + "aXc\n" + data + "aXc\n"), text);
}

async function checkCommandExit(page: Page) {
    const results = await page.evaluate(async () => {
        type Session = {
            compile_source_with_vfs_and_profile(path: string, text: string, files: object, profile: string): Uint8Array;
            free(): void;
        };
        const api: { CompilerSession: new () => Session } = Reflect.get(window, "wasmBindings");
        const compiler = new api.CompilerSession();
        const answers: { type: string; code?: number; phase?: string }[] = [];
        try {
            for (const value of ["0", "7", '#intrinsic "unreachable"']) {
                const source = "#entry main\n#target std\n#no_prelude\nfn main %fn void i32 \\void:\n    " + value + "\n";
                const bin = compiler.compile_source_with_vfs_and_profile("/exit.nepl", source, {}, "release");
                const worker = new Worker("./dist_ts/runtime/worker.js", { type: "module" });
                try {
                    answers.push(await new Promise((resolve, reject) => {
                        worker.onmessage = ({ data }) => resolve(data);
                        worker.onerror = event => reject(new Error(event.message));
                        worker.postMessage({ type: "run-wasm", bin, args: [], env: {}, vfsData: {}, sab: null, guiSab: null });
                    }));
                } finally {
                    worker.terminate();
                }
            }
        } finally {
            compiler.free();
        }
        return answers;
    });
    assert.deepEqual(results.slice(0, 2), [{ type: "exit", code: 0 }, { type: "exit", code: 7 }]);
    assert.equal(results[2].type, "error");
    assert.equal(results[2].phase, "runtime");
}

async function checkSplitSelection(page: Page) {
    const result = await page.evaluate(async () => {
        type Panel = { leafId: string };
        type Command = (line: string) => void;
        const manager = window.panelManager as {
            getFocusedEditorRuntime(): Panel;
            getFocusedTerminalRuntime(): Panel & { terminal: { executeCommand: Command } };
            getActiveEditorTabPath(): string | null;
            closePanel(id: string): void;
            splitPanel(id: string, direction: "h"): void;
            setFocusedLeaf(id: string): void;
        } & typeof window.panelManager;
        const run = document.querySelector<HTMLButtonElement>("#run-button")!;
        const first = manager.getFocusedEditorRuntime();
        const left = manager.getFocusedTerminalRuntime();
        const original = manager.getActiveEditorTabPath();
        manager.splitPanel(left.leafId, "h");
        const right = manager.getFocusedTerminalRuntime();
        manager.splitPanel(first.leafId, "h");
        const second = manager.getFocusedEditorRuntime();
        const commands: string[] = [];
        const executeLeft = left.terminal.executeCommand;
        const executeRight = right.terminal.executeCommand;
        left.terminal.executeCommand = line => commands.push("left " + line);
        right.terminal.executeCommand = line => commands.push("right " + line);
        try {
            // 二つのエディタに同じ文書が開かれていても、別パネルの実行へ引き継がない。
            const samePath = manager.getActiveEditorTabPath() === original;
            run.click();
            manager.setFocusedLeaf(first.leafId);
            await Promise.resolve();
            manager.setFocusedLeaf(second.leafId);
            run.click();
            manager.setFocusedLeaf(left.leafId);
            await Promise.resolve();
            manager.setFocusedLeaf(right.leafId);
            manager.setFocusedLeaf(second.leafId);
            run.click();
            await Promise.resolve();
            const keptEditor = manager.getFocusedEditorRuntime() === second;
            const keptTerminal = manager.getFocusedTerminalRuntime() === right;
            run.click();
            await Promise.resolve();
            return { samePath, distinct: first !== second && left !== right, original, commands, keptEditor, keptTerminal };
        } finally {
            left.terminal.executeCommand = executeLeft;
            right.terminal.executeCommand = executeRight;
            manager.closePanel(right.leafId);
            manager.closePanel(second.leafId);
            manager.setFocusedLeaf(first.leafId);
        }
    });
    assert.ok(result.original);
    assert.ok(result.samePath && result.distinct && result.keptEditor && result.keptTerminal);
    assert.deepEqual(result.commands, Array(2).fill("right neplg2 run -i " + result.original));
}

async function checkParallelRun(page: Page) {
    // 同じタスクで Stop を押し、フォント取得の継続処理からの実行を禁止する。
    const before = await terminalText(page);
    await page.evaluate(() => {
        document.querySelector<HTMLButtonElement>("#run-button")!.click();
        document.querySelector<HTMLButtonElement>("#stop-button")!.click();
    });
    assert.equal(await terminalText(page), before);
    const probe = await page.evaluateHandle(() => {
        type Destination = { leafId: string; terminal: { shell: { isRunning: boolean } } };
        const manager = window.panelManager as typeof window.panelManager & {
            getFocusedTerminalRuntime(): Destination;
            setFocusedLeaf(id: string): void;
            closePanel(id: string): void;
        };
        const current = () => manager.getFocusedTerminalRuntime() as Destination;
        const original = current();
        const added = new Set<string>();
        let resident: Destination;
        const { vfs } = manager.getFocusedTerminalRuntime().terminal.shell;
        const button = document.querySelector<HTMLButtonElement>("#run-button")!;
        const post = Worker.prototype.postMessage;
        const terminate = Worker.prototype.terminate;
        const prefix = "/work/switch_";
        const events: string[] = [];
        let analyzing: Worker | undefined;
        let running: Worker | undefined;
        let exit: number | undefined;
        Worker.prototype.terminate = function() {
            if (this === analyzing) events.push("stop analysis");
            if (this === running) events.push("stop execution");
            terminate.call(this);
        };
        Worker.prototype.postMessage = function(message: any, ...extra: any[]) {
            if (message.type === "analyze" && message.path?.startsWith(prefix)) {
                events.push("analyze " + message.path);
                // 最初の文書の解析応答を保留し、端末での待機中に次の文書を開く。
                if (message.path === prefix + "1.nepl") {
                    analyzing = this;
                    return;
                }
            } else if (message.type === "execute-neplg2") {
                events.push("compile " + message.entryPath);
            } else if (message.type === "run-wasm") {
                events.push(message.bin instanceof WebAssembly.Module ? "prepared" : "bytes");
                // 二つ目の文書は、終了を通知しない常駐プログラムと同じ状態にする。
                if (!running) {
                    running = this;
                    resident = current();
                    if (resident !== original) added.add(resident.leafId);
                    return;
                }
                this.addEventListener("message", ({ data }) => {
                    if (data.type === "exit") exit = data.code;
                });
            }
            return Reflect.apply(post, this, [message, ...extra]);
        };
        return {
            run(n: number) {
                const path = prefix + n + ".nepl";
                vfs.writeFile(path, "#entry main\n#target std\n#no_prelude\nfn main %fn void i32 \\void: " + n + "\n");
                manager.openFileInFocusedEditor(path);
                button.click();
            },
            waiting: () => !!analyzing,
            executing: () => !!running,
            finished: () => exit !== undefined,
            result() {
                const selected = current();
                if (selected !== original) added.add(selected.leafId);
                return { events, exit, separate: selected !== resident, alive: resident.terminal.shell.isRunning };
            },
            stop() {
                manager.setFocusedLeaf(resident.leafId);
                document.querySelector<HTMLButtonElement>("#stop-button")!.click();
            },
            restore() {
                for (const id of added) manager.closePanel(id);
                manager.setFocusedLeaf(original.leafId);
                Worker.prototype.postMessage = post;
                Worker.prototype.terminate = terminate;
            },
        };
    });
    try {
        await probe.evaluate(p => p.run(1));
        await page.waitForFunction(p => p.waiting(), probe);
        assert.match(await terminalText(page), /Preparing Wasm with the editor/);
        await probe.evaluate(p => p.run(2));
        await page.waitForFunction(p => p.executing(), probe);
        const terminals = page.locator(".terminal-content .xterm");
        const beforeRun = await terminals.count();
        await probe.evaluate(p => p.run(3));
        await page.waitForFunction(p => p.finished(), probe);
        assert.equal(await terminals.count(), beforeRun + 1);
        const { events, exit, separate, alive } = await probe.evaluate(p => p.result());
        assert.ok(separate && alive);
        assert.equal(exit, 3);
        assert.deepEqual(events, [
            "analyze /work/switch_1.nepl", "stop analysis",
            "analyze /work/switch_2.nepl", "prepared",
            "analyze /work/switch_3.nepl", "prepared",
        ]);
        await page.locator("#stop-button").click();
        assert.ok(await probe.evaluate(p => p.result().alive));
        await probe.evaluate(p => p.stop());
        await page.waitForFunction(p => !p.result().alive, probe);
        assert.deepEqual((await probe.evaluate(p => p.result())).events, [...events, "stop execution"]);
    } finally {
        await probe.evaluate(p => p.restore());
        await probe.dispose();
    }
}

async function checkPreparedRun(page: Page, t: import("node:test").TestContext) {
    await page.setViewportSize({ width: 1340, height: 900 });
    const entry = (n: number) => String.raw`#entry main
#target std
#no_prelude
#import "./ready_value" as *
fn main %impure fn void i32 \void:
    emit "entry ${n}\n" ${n}
`;
    const dependency = (changed: boolean) => String.raw`#no_prelude
#import "core/result" as *
#import "std/stdio/write/text" as *
pub fn emit %impure fn str impure fn i32 i32 \text\status:
    unwrap_ok write_stdout text
    unwrap_ok write_stdout "dependency ${changed ? "B" : "A"}\n"
    ${changed ? "29" : "status"}
`;
    const probe = await page.evaluateHandle(({ previous, source, changed, original, updated }) => {
        const path = "/work/ready.nepl";
        const imported = "/work/ready_value.nepl";
        const manager = window.panelManager;
        const { shell } = manager.getFocusedTerminalRuntime().terminal;
        const vfs = shell.vfs as typeof shell.vfs & { readFile(path: string): unknown };
        const post = Worker.prototype.postMessage;
        const cleanup = new AbortController();
        const options = { capture: true, signal: cleanup.signal };
        let ready: WebAssembly.Module | null | undefined;
        const makeSample = (start: number, trigger: string) => ({
            start, trigger, analyze: 0, compile: 0, generatedWasm: 0,
            binaries: [] as string[], firstStdoutMs: null as number | null,
            requestMs: null as number | null, retainedFiles: 0,
            stdout: "", exit: null as number | null,
        });
        const runs: ReturnType<typeof makeSample>[] = [];
        // click の標準ハンドラに先行して記録する。Playwright による操作前の待機時間は含まない。
        const start = (trigger: string) => runs.push(makeSample(performance.now(), trigger));
        const button = document.querySelector<HTMLButtonElement>("#run-button")!;
        button.addEventListener("click", () => start("click"), options);

        Worker.prototype.postMessage = function(message: any, ...extra: any[]) {
            const run = runs.at(-1);
            if (message.type === "analyze" && message.path === path) {
                if (run) run.analyze++;
                const listener = ({ data }: MessageEvent) => {
                    if (data.requestId !== message.requestId) return;
                    this.removeEventListener("message", listener, true);
                    if (run && data.prepared?.wasm instanceof Uint8Array) run.generatedWasm++;
                    if (!run && message.text === source && message.vfsSnapshot?.[imported] === original) {
                        ready = data.prepared?.module instanceof WebAssembly.Module ? data.prepared.module : null;
                    }
                };
                this.addEventListener("message", listener, options);
            } else if (run && message.type === "execute-neplg2") {
                run.compile++;
                this.addEventListener("message", ({ data }) => {
                    if (data.type === "compile_result" && data.outputs.wasm instanceof Uint8Array) run.generatedWasm++;
                }, { ...options, once: true });
            } else if (run && message.type === "run-wasm") {
                run.requestMs = performance.now() - run.start;
                run.retainedFiles = Object.values(message.vfsData).filter(value => value === null).length;
                run.binaries.push(message.bin === ready ? "prepared" :
                    message.bin instanceof Uint8Array ? "bytes" : "unexpected");
                const decoder = new TextDecoder();
                // fd_write は標準エラー出力にも stdout メッセージを使う。最初の非空の fd 1 だけを計時する。
                this.addEventListener("message", ({ data }) => {
                    const now = performance.now();
                    if (data.type === "stdout" && data.fd === 1 && data.data.byteLength > 0) {
                        run.firstStdoutMs ??= now - run.start;
                        run.stdout += decoder.decode(data.data, { stream: true });
                    } else if (data.type === "exit") {
                        run.stdout += decoder.decode();
                        run.exit = data.code;
                    }
                }, options);
            }
            return Reflect.apply(post, this, [message, ...extra]);
        };
        return {
            edit() {
                vfs.writeFile(imported, original);
                vfs.writeFile(path, previous);
                manager.openFileInFocusedEditor(path);
                manager.getFirstEditorRuntime().editor.replaceDocument({ path, text: source, editable: true });
            },
            settled: () => ready !== undefined,
            prepared: () => ready instanceof WebAssembly.Module && vfs.readFile(path) === previous,
            finished: () => runs.length > 0 && runs.every(run => run.exit != null),
            samples: () => runs,
            repeat: async () => {
                const run = (trigger: string) => {
                    start(trigger);
                    return shell.cmdNeplg2(["run", "-i", path]);
                };
                const again = await run("shell");
                vfs.writeFile(imported, updated);
                const dependencyOnly = await run("dependency");
                vfs.writeFile(imported, original);
                vfs.writeFile(path, changed);
                const entryOnly = await run("entry");
                return [again, dependencyOnly, entryOnly];
            },
            restore() {
                cleanup.abort();
                Worker.prototype.postMessage = post;
            },
        };
    }, { previous: entry(5), source: entry(17), changed: entry(23), original: dependency(false), updated: dependency(true) });
    try {
        await probe.evaluate(p => p.edit());
        await page.waitForFunction(p => p.settled(), probe);
        assert.ok(await probe.evaluate(p => p.prepared()), "the editor must prepare the unsaved input");
        await page.locator("#run-button").click();
        await page.waitForFunction(p => p.finished(), probe);
        assert.match(await terminalText(page), /entry 17\ndependency A\nProgram exited with code 17/);
        const results = await probe.evaluate(p => p.repeat());
        assert.deepEqual(results, [17, 29, 23].map(n => `Program exited with code ${n}`));
        // シェルが終了を通知した後に、同じイベントを記録するリスナーが実行される場合がある。
        await page.waitForFunction(p => p.finished(), probe);
        const runs = await probe.evaluate(p => p.samples());
        assert.deepEqual(runs.map(r => r.trigger), ["click", "shell", "dependency", "entry"]);
        assert.deepEqual(runs.map(r => r.exit), [17, 17, 29, 23]);
        assert.deepEqual(runs.map(r => r.stdout), [
            "entry 17\ndependency A\n", "entry 17\ndependency A\n",
            "entry 17\ndependency B\n", "entry 23\ndependency A\n",
        ]);
        for (const run of runs) {
            const fresh = run.trigger === "click" || run.trigger === "shell";
            assert.deepEqual(run.binaries, [fresh ? "prepared" : "bytes"], run.trigger);
            assert.ok(run.retainedFiles > 0, run.trigger);
            assert.equal(run.analyze, 0, run.trigger);
            assert.equal(run.compile, fresh ? 0 : 1, run.trigger);
            assert.equal(run.generatedWasm, fresh ? 0 : 1, run.trigger);
            assert.ok(run.firstStdoutMs !== null && Number.isFinite(run.firstStdoutMs) && run.firstStdoutMs >= 0);
            t.diagnostic("J04 " + JSON.stringify({
                trigger: run.trigger, firstStdoutMs: run.firstStdoutMs,
                requestMs: run.requestMs, retainedFiles: run.retainedFiles,
                analysisRequests: run.analyze, compileRequests: run.compile, generatedWasm: run.generatedWasm,
            }));
        }
    } finally {
        await probe.evaluate(p => p.restore());
        await probe.dispose();
    }
}

async function checkRepl(page: Page) {
    await page.setViewportSize({ width: 1340, height: 900 });
    await page.getByText("rpn.nepl", { exact: true }).first().click();
    await page.locator("#run-button").click();
    const rows = page.locator(".terminal-content .xterm-rows");
    await rows.getByText("RPN REPL", { exact: false }).first().waitFor({ timeout: 80000 });
    await page.evaluate(() => window.playgroundScreen.focus());
    const keys = page.keyboard;
    await keys.insertText("1 2 +");
    await keys.press("Enter");
    await rows.getByText("ok: result = 3", { exact: false }).first().waitFor();
    await page.evaluate(() => window.playgroundScreen.paste("2 7 -\n5 6 *\n"));
    await rows.getByText("ok: result = 30", { exact: false }).first().waitFor();
    assert.match(await terminalText(page), /ok: result = -5[\s\S]*ok: result = 30/);
    await keys.press("Control+z");
    await keys.insertText("4 5 +");
    // 1 回目は改行を付けずに転送し、2 回目でその行の read_line を終える。
    await keys.press("Control+d");
    await keys.press("Control+d");
    await rows.getByText("ok: result = 9", { exact: false }).first().waitFor();
    await keys.press("Control+d");
    await rows.getByText("bye", { exact: false }).first().waitFor();
    const text = await terminalText(page);
    assert.match(text, /bye\n\[nepl\]\[\/\]>$/);
    assert.doesNotMatch(text, /Execution Failed/);
}

async function checkGui(page: Page) {
    await page.setViewportSize({ width: 1100, height: 800 });
    const result = await page.evaluate(async () => {
        const load = (file: string) => import(new URL("dist_ts/gui-preview/" + file + ".js", document.baseURI).href);
        const runtime = await load("runtime-bridge");
        const { GuiWebStdoutProtocolParser } = await load("stdout-protocol");
        function present() {
            const [event] = new GuiWebStdoutProtocolParser().pushText(
                "NEPLG2_GUI_FRAME_BEGIN 7 220 142 Counter\nNEPLG2_GUI_FRAME_END\n");
            return runtime.presentGuiWebRuntimeFrame(event.frame);
        }
        const opened = present();
        if (opened.kind !== "ok") throw new Error(JSON.stringify(opened));
        const frame = document.querySelector<HTMLElement>(".gui-floating-window")!;
        const rect = frame.querySelector("canvas")!.getBoundingClientRect();
        const zIndex = frame.style.zIndex;
        window.playgroundScreen.focus();
        const focus = document.activeElement;
        present();
        const stable = document.activeElement === focus && zIndex === frame.style.zIndex;
        frame.querySelector<HTMLButtonElement>('[title="Minimize GUI window"]')!.click();
        present();
        const minimized = frame.classList.contains("is-minimized");
        document.querySelector<HTMLButtonElement>(".gui-window-dock-item")!.click();
        const restored = !frame.classList.contains("is-minimized");
        const input = await load("input-bridge");
        function requestClose(element: HTMLElement, windowId: number) {
            const requested: number[] = [];
            const listener = {
                kind: "gui-input-listener",
                onInputEvent(event: { kind: string; windowKind?: string; windowId: number }) {
                    if (event.kind === "window" && event.windowKind === "close-requested") requested.push(event.windowId);
                },
            };
            input.registerGuiWebInputEventListener(listener);
            try {
                element.querySelector<HTMLButtonElement>('[title="Close GUI window"]')!.click();
                const removed = !element.isConnected;
                // Worker の終了処理が同じウィンドウを解放しても閉鎖要求は再送しない。
                const cleanup = runtime.closeGuiWebRuntimeHostFrameWindow({ windowId });
                return { requested, removed, cleanup: cleanup.kind };
            } finally {
                input.unregisterGuiWebInputEventListener(listener);
            }
        }
        const frameClose = requestClose(frame, 7);

        const video = await load("video-memory-surface");
        const surface = video.createGuiVideoMemorySurface(2, 1, 2).value;
        function draw(pixels: number[], dirty: object) {
            const slot = video.acquireGuiVideoMemoryWriteSlot(surface).value;
            slot.pixels.set(pixels);
            video.publishGuiVideoMemoryWriteSlot(slot, dirty);
            const status = runtime.presentGuiWebRuntimeVideoMemory({
                windowId: 8, title: "pixels", buffer: surface.buffer,
            });
            if (status.kind !== "ok") throw new Error(JSON.stringify(status));
        }
        draw([255, 0, 0, 255, 0, 255, 0, 255], { kind: "full" });
        draw([0, 0, 0, 0, 0, 0, 255, 255], { kind: "rect", x: 1, y: 0, width: 1, height: 1 });
        const canvas = document.querySelector<HTMLCanvasElement>(".gui-floating-window canvas")!;
        document.querySelector<HTMLElement>(".gui-window-titlebar")!.dispatchEvent(new MouseEvent("dblclick"));
        const rgba = Array.from(canvas.getContext("2d")!.getImageData(0, 0, 2, 1).data);
        const videoClose = requestClose(canvas.closest<HTMLElement>(".gui-floating-window")!, 8);
        return { size: [rect.width, rect.height], stable, minimized, restored, rgba, frameClose, videoClose };
    });
    assert.deepEqual(result, {
        size: [220, 142], stable: true, minimized: true, restored: true,
        frameClose: { requested: [7], removed: true, cleanup: "ok" },
        videoClose: { requested: [8], removed: true, cleanup: "ok" },
        rgba: [255, 0, 0, 255, 0, 0, 255, 255],
    });
}

// 実際のフォントと Wasm を読み込み、標準出力から表示された画素を検査する。
async function checkVectorText(page: Page) {
    await page.evaluate(async () => {
        const load = (file: string) => import(new URL("dist_ts/gui-preview/" + file + ".js", document.baseURI).href);
        const runtime = await load("runtime-bridge");
        const { GuiWebStdoutProtocolParser } = await load("stdout-protocol");
        const [event] = new GuiWebStdoutProtocolParser().pushText([
            "NEPLG2_GUI_FRAME_BEGIN 9 220 142 Text",
            "NEPLG2_GUI_FILL_RECT 0 0 80 40 5 15 44 255",
            "NEPLG2_GUI_TEXT_RUN 4 7 28 left 243 123 29 219 AあO",
            "NEPLG2_GUI_VERTICAL_TEXT_LINES 168 8 24 left 255 255 255 255 2",
            "日本", "語",
            "NEPLG2_GUI_TEXT_LINES 4 58 24 left 255 255 255 255 2",
            "日本", "語",
            "NEPLG2_GUI_FRAME_END", "",
        ].join("\n"));
        if (event?.kind !== "frame") throw new Error(JSON.stringify(event));
        const status = runtime.presentGuiWebRuntimeFrame(event.frame);
        if (status.kind !== "ok") throw new Error(JSON.stringify(status));
    });
    try {
        await page.waitForFunction(() => {
            const canvas = document.querySelector<HTMLCanvasElement>(".gui-floating-window canvas");
            const ctx = canvas?.getContext("2d");
            return ctx && ctx.getImageData(0, 0, 1, 1).data[0] === 5;
        }, undefined, { timeout: 12000 });
        const result = await page.evaluate(async () => {
            const ctx = document.querySelector<HTMLCanvasElement>(".gui-floating-window canvas")!.getContext("2d")!;
            const rgba = ctx.getImageData(0, 0, 80, 40).data;
            const hash = await crypto.subtle.digest("SHA-256", new Uint8Array(rgba));
            const painted = (x: number, y: number) => ctx.getImageData(x + 3, y + 3, 18, 18).data
                .some((channel, index) => index % 4 === 0 && channel > 128);
            return {
                digest: Array.from(new Uint8Array(hash), n => n.toString(16).padStart(2, "0")).join(""),
                columns: [painted(168, 8), painted(168, 32), painted(144, 8), painted(144, 32)],
                rows: [painted(4, 58), painted(29, 58), painted(4, 82), painted(29, 82)],
            };
        });
        assert.deepEqual(result, {
            digest: "c9c6c4b14dd2fffabb9affb47529212bc2796157dae4c9f07ce733f1a1fa7ef5",
            columns: [true, true, true, false],
            rows: [true, true, true, false],
        });
        const previousFrameKept = await page.evaluate(async () => {
            const load = (file: string) => import(new URL("dist_ts/gui-preview/" + file + ".js", document.baseURI).href);
            const runtime = await load("runtime-bridge");
            const { GuiWebStdoutProtocolParser } = await load("stdout-protocol");
            const canvas = document.querySelector<HTMLCanvasElement>(".gui-floating-window canvas")!;
            const ctx = canvas.getContext("2d")!;
            const pixels = () => ctx.getImageData(0, 0, canvas.width, canvas.height).data;
            const before = pixels();
            const [event] = new GuiWebStdoutProtocolParser().pushText([
                "NEPLG2_GUI_FRAME_BEGIN 9 220 142 Text",
                "NEPLG2_GUI_FILL_RECT 0 0 80 40 255 255 255 255",
                "NEPLG2_GUI_TEXT_RUN 4 7 28 left 0 0 0 255 A\u0378",
                "NEPLG2_GUI_FRAME_END", "",
            ].join("\n"));
            if (event?.kind !== "frame") throw new Error(JSON.stringify(event));
            runtime.presentGuiWebRuntimeFrame(event.frame);
            const after = pixels();
            return after.length === before.length && after.every((value, i) => value === before[i]);
        });
        assert.equal(previousFrameKept, true);
        assert.match(await page.locator("#gui-debug-detail").textContent() ?? "", /window 9: render error missing-glyph/);
    } finally {
        await page.evaluate(async () => {
            const runtime = await import(new URL("dist_ts/gui-preview/runtime-bridge.js", document.baseURI).href);
            runtime.closeGuiWebRuntimeHostFrameWindow({ windowId: 9 });
        });
    }
}

async function checkCompactLayout(page: Page) {
    for (const width of [390, 764, 1024]) {
        await page.setViewportSize({ width, height: 720 });
        const menu = page.locator("#tools-button");
        const compact = await menu.isVisible();
        if (compact) {
            await menu.click();
            assert.equal(await menu.getAttribute("aria-expanded"), "true");
        }
        const positions = await page.evaluate(() => {
            const logo = document.querySelector(".logo")!.getBoundingClientRect();
            const link = document.querySelector(".header-link")!.getBoundingClientRect();
            const stop = document.querySelector("#stop-button")!.getBoundingClientRect();
            const header = document.querySelector(".app-header")!.getBoundingClientRect();
            const debug = document.querySelector(".gui-debug-toggle")!.getBoundingClientRect();
            const terminal = document.querySelector(".terminal-content")!.getBoundingClientRect();
            return [link.width > 0 && link.left >= 0 && link.right <= innerWidth && link.bottom <= innerHeight,
                logo.right <= link.left || logo.bottom <= link.top, stop.right <= innerWidth,
                stop.bottom <= header.bottom, debug.top >= terminal.bottom];
        });
        assert.ok(positions.every(Boolean), JSON.stringify({ width, positions }));
        if (compact) {
            await page.keyboard.press("Escape");
            assert.equal(await menu.getAttribute("aria-expanded"), "false");
            assert.equal(await page.locator(".header-link").first().isVisible(), false);
        }
    }
}

type DiagnosticExample = {
    source: string;
    code: string;
    token: string;
    message: RegExp;
    help: RegExp;
    related: RegExp[];
    note?: RegExp;
};

async function checkOverloadDiagnostic(page: Page) {
    await checkDiagnosticAtBothWidths(page, {
        source: String.raw`#entry main
#target core
#no_prelude
fn combine %fn bool fn bool bool \p\_: p
fn combine %fn i32 fn i32 i32 \n\_: n
fn main %fn void i32 \void:
    // 引数の型を照合する。𠮷
    combine true 2
`, code: "type.overload.no_match", token: "true",
        message: /argument 1.*bool.*expected .i32/,
        help: /i32.*both arguments/,
        related: [/5:4.*candidate .combine %fn i32/],
        note: /argument types.*bool.*i32/,
    });

    const definitions = String.raw`#entry main
#target core
#no_prelude
trait Number:
    fn value %fn Self i32 \_: 0
trait Switch:
    fn value %fn Self i32 \_: 0
fn read <.T: Switch> %impure fn .T i32 \x: Switch::value x
fn read <.T: Number> %fn .T i32 \x: Number::value x
fn main %impure fn void i32 \void:
`;
    await checkDiagnosticAtBothWidths(page, {
        source: definitions + "    let f @read<str>\n    0\n",
        code: "type.trait_bound.unsatisfied", token: "read",
        message: /no matching definition.*read.*trait bounds/,
        help: /satisfies all the bounds of one definition/,
        related: [/8:4.*str.*implement .Switch/, /9:4.*str.*implement .Number/],
    });
    await checkDiagnosticAtBothWidths(page, {
        source: definitions + "    let f @read<i32, bool>\n    0\n",
        code: "type.overload.type_args_mismatch", token: "read",
        message: /wrong number of type arguments.*read.*expected 1, found 2/,
        help: /omit the type arguments for inference/,
        related: [/8:4.*one type parameter/, /9:4.*one type parameter/],
    });

    await checkDiagnosticAtBothWidths(page, {
        source: String.raw`#entry main
#target core
#no_prelude
trait Printable:
    fn show %fn Self str \_: ""
impl Printable for str:
    fn show %fn str str \s: s
struct Sink:
    value %i32
struct Input:
    value %i32
fn emit <.T: Printable> %fn Sink fn .T i32 \_\_: 1
fn emit <.T: Printable> %fn .T fn Sink i32 \_\_: 2
fn main %fn void i32 \void:
    let input Input 1
    input |> emit "x"
`, code: "type.overload.no_match", token: "input",
        message: /argument 1.*Input.*expected .Sink/,
        help: /Sink/,
        related: [/12:4.*candidate .emit.*Sink.*Printable/],
        note: /argument types.*Input.*str/,
    });
}

async function checkDiagnosticAtBothWidths(page: Page, example: DiagnosticExample) {
    await page.evaluate(text => {
        const editor = window.panelManager.getFirstEditorRuntime().editor;
        editor.setLanguage("nepl");
        editor.replaceDocument({ path: "/work/argument.nepl", text, editable: true });
    }, example.source);
    await page.waitForFunction(code => window.panelManager.getFirstEditorRuntime().editor.getRawEditor()
        .diagnostics.some(d => d.code === code), example.code);
    for (const width of [1140, 320]) {
        await page.setViewportSize({ width, height: 720 });
        const location = await page.evaluate(async code => {
            const editor = window.panelManager.getFirstEditorRuntime().editor.getRawEditor();
            const diagnostic = editor.diagnostics.find(d => d.code === code)!;
            await editor.inputHandler.handleHover(diagnostic.startIndex, innerWidth - 4, innerHeight - 3);
            const popup = document.querySelector("#general-popup")!;
            const rect = popup.getBoundingClientRect();
            return {
                token: editor.text.slice(diagnostic.startIndex, diagnostic.endIndex),
                inside: rect.left >= 0 && rect.top >= 0 && rect.right <= innerWidth && rect.bottom <= innerHeight,
                overflow: popup.scrollWidth > popup.clientWidth,
            };
        }, example.code);
        assert.deepEqual(location, { token: example.token, inside: true, overflow: false }, example.code);
        const popup = page.locator("#general-popup");
        assert.equal(await popup.locator(".diagnostic-code").textContent(), `error[${example.code}]`);
        assert.match(await popup.locator(".diagnostic-message").innerText(), example.message);
        assert.match(await popup.locator(".diagnostic-help").innerText(), example.help);
        const related = (await popup.locator(".diagnostic-related").allTextContents()).join("\n");
        for (const label of example.related) assert.match(related, label);
        if (example.note) {
            const notes = (await popup.locator(".diagnostic-note").allTextContents()).join("\n");
            assert.match(notes, example.note);
        }
    }
}

test("Playground in Chrome", { timeout: 128000 }, async t => {
    const dist = process.env.NEPL_DIST || (fs.existsSync("dist/index.html") ? "dist" : "web/dist");
    assert.ok(fs.existsSync(path.join(dist, "index.html")), "Run trunk build before the browser tests.");
    // Trunk の初期化が 1 秒を超える環境でも、初期文書は VFS への登録後に開く。
    let beforeMain: (() => Promise<void>) | undefined;
    const server = serve(dist, 1200, () => beforeMain?.());
    await new Promise<void>(resolve => server.listen(0, "127.0.0.1", resolve));
    t.after(() => server.close());
    const address = server.address();
    assert.ok(address && typeof address !== "string");
    const url = "http://127.0.0.1:" + address.port + "/NEPLg2/";
    const browser: Browser = await chromium.launch(process.env.CHROME_PATH
        ? { executablePath: process.env.CHROME_PATH } : { channel: "chrome" });
    t.after(() => browser.close());
    const page = await browser.newPage({ viewport: { width: 1340, height: 900 } });
    const errors: string[] = [];
    page.on("pageerror", error => errors.push(error.message));
    await t.test("delayed compiler startup mounts the initial document once", async () => {
        await openPlayground(page, url);
        assert.ok(await page.evaluate(() => crossOriginIsolated && typeof SharedArrayBuffer === "function"));
        assert.equal(await page.locator(".terminal-content .xterm").count(), 1);
        assert.ok(await page.evaluate(() =>
            window.panelManager.getFirstEditorRuntime().editor.getRawEditor().text.length > 0));
    });
    await t.test("the compiler can finish before the application module loads", async t => {
        const late = await browser.newPage();
        t.after(() => late.close());
        late.on("pageerror", error => errors.push(error.message));
        // サーバーが分離ヘッダーを付与する構成では、初期化中の再読み込みが発生しない。
        await late.route(url, async route => {
            const response = await route.fetch();
            await route.fulfill({ response, headers: {
                ...response.headers(),
                "Cross-Origin-Embedder-Policy": "require-corp",
                "Cross-Origin-Opener-Policy": "same-origin",
            } });
        });
        await late.addInitScript(() => {
            window.addEventListener("TrunkApplicationStarted", () => {
                document.documentElement.dataset.compilerReady = "true";
            }, { once: true });
        });
        let delayed = false;
        beforeMain = async () => {
            await late.waitForFunction(() => document.documentElement?.dataset.compilerReady === "true");
            delayed = true;
        };
        t.after(() => { beforeMain = undefined; });
        await openPlayground(late, url);
        assert.equal(delayed, true);
        assert.equal(await late.locator(".terminal-content .xterm").count(), 1);
        assert.ok(await late.evaluate(() =>
            window.panelManager.getFirstEditorRuntime().editor.getRawEditor().text.length > 0));
    });
    await t.test("input editing, history and reflow", () => editCommand(page));
    await t.test("frame size, focus, minimize, restore and partial redraw", () => checkGui(page));
    await t.test("vector glyphs, Japanese columns and multiline text", () => checkVectorText(page));
    await t.test("header and terminal remain accessible at narrow widths", () => checkCompactLayout(page));
    await t.test("WASI stdin handles interactive lines, paste and EOF", () => checkRepl(page));
    await t.test("WASI exit status is distinct from a trap", () => checkCommandExit(page));
    await t.test("output and cursor match tmux", () => compareTerminal(page));
    await t.test("Run reuses a prepared unsaved edit and rejects stale code", t => checkPreparedRun(page, t));
    await t.test("Run cancels stale preparation and preserves an active program in its own terminal", () => checkParallelRun(page));
    await t.test("overload diagnostics include the failing argument, declaration and help", () => checkOverloadDiagnostic(page));
    await t.test("Run preserves the selected editor and terminal across split panels", () => checkSplitSelection(page));
    assert.deepEqual(errors, []);
});

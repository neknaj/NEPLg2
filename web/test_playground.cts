// Trunk が生成した Playground を、GitHub Pages と同じサブディレクトリから開く。
import type { Browser, Page } from "playwright-core";
import type { Terminal } from "@xterm/xterm";

const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const http: typeof import("node:http") = require("node:http");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { chromium }: typeof import("playwright-core") = require("playwright-core");

function serve(dist: string) {
    const root = path.resolve(dist);
    const mime: Record<string, string> = {
        ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".mjs": "text/javascript",
        ".wasm": "application/wasm", ".css": "text/css", ".json": "application/json", ".ttf": "font/ttf",
    };
    const base = "/NEPLg2/";
    return http.createServer((req, res) => {
        const url = new URL(req.url!, "http://localhost");
        const relative = url.pathname.slice(base.length) || "index.html";
        const file = path.resolve(root, relative);
        if (!url.pathname.startsWith(base) || !file.startsWith(root + path.sep) || !fs.statSync(file, { throwIfNoEntry: false })?.isFile()) {
            res.writeHead(404).end();
            return;
        }
        res.setHeader("Content-Type", mime[path.extname(file)] ?? "application/octet-stream");
        fs.createReadStream(file).pipe(res);
    });
}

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

declare global {
    interface Window {
        playgroundScreen: Terminal;
        panelManager: {
            openFileInFocusedEditor(path: string): void;
            getFocusedTerminalRuntime(): { terminal: { screen: Terminal; shell: {
                cmdNeplg2(args: string[]): Promise<unknown>;
                vfs: { writeFile(path: string, text: string): void };
            } } };
            getFirstEditorRuntime(): { editor: {
                setLanguage(id: string): void;
                replaceDocument(doc: { path: string; text: string; editable: boolean }): void;
                getRawEditor(): {
                    text: string;
                    diagnostics: { code: string; startIndex: number; endIndex: number }[];
                    inputHandler: { handleHover(pos: number, x: number, y: number): Promise<void> };
                };
            } };
        };
    }
}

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

async function openPlayground(page: Page, url: string) {
    await page.goto(url, { waitUntil: "domcontentloaded" });
    await page.locator(".terminal-content .xterm").waitFor();
    // Service Worker による再読み込み後、端末の生成から操作対象の登録まで待つ。
    await page.waitForFunction(() => window.panelManager?.getFocusedTerminalRuntime()?.terminal.screen != null);
    await page.evaluate(async () => {
        window.playgroundScreen = window.panelManager.getFocusedTerminalRuntime().terminal.screen;
        await document.fonts.ready;
        window.playgroundScreen.focus();
    });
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
            for (const value of ["0", "7", '#intrinsic "unreachable" <> ()']) {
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

async function checkPreparedRun(page: Page) {
    await page.setViewportSize({ width: 1340, height: 900 });
    const path = "/work/ready.nepl";
    const text = (n: number) => `#entry main\n#target std\n#no_prelude\nfn main %fn void i32 \\void: ${n}\n`;
    await page.evaluate(({ path, previous, source }) => {
        const manager = window.panelManager;
        const { shell } = manager.getFocusedTerminalRuntime().terminal;
        const events: string[] = [];
        const post = Worker.prototype.postMessage;
        Worker.prototype.postMessage = function(message: any, ...extra: any[]) {
            if (message.type === "analyze" && message.text === source) {
                const listener = ({ data }: MessageEvent) => {
                    if (data.requestId !== message.requestId) return;
                    this.removeEventListener("message", listener);
                    events.push(data.prepared?.module instanceof WebAssembly.Module ? "ready" : "failed");
                };
                this.addEventListener("message", listener);
            }
            if (message.type === "execute-neplg2") events.push("compile");
            if (message.type === "run-wasm") events.push(message.bin instanceof WebAssembly.Module ? "module" : "bytes");
            return Reflect.apply(post, this, [message, ...extra]);
        };
        Reflect.set(window, "preparationEvents", events);
        Reflect.set(window, "restoreWorkerPost", () => { Worker.prototype.postMessage = post; });
        shell.vfs.writeFile(path, previous);
        manager.openFileInFocusedEditor(path);
        manager.getFirstEditorRuntime().editor.replaceDocument({ path, text: source, editable: true });
    }, { path, previous: text(5), source: text(17) });
    try {
        await page.waitForFunction(() => Reflect.get(window, "preparationEvents").length > 0);
        const events = () => page.evaluate(() => Reflect.get(window, "preparationEvents"));
        assert.deepEqual(await events(), ["ready"]);
        await page.locator("#run-button").click();
        await page.locator(".terminal-content .xterm-rows").getByText("Program exited with code 17", { exact: false }).first().waitFor();
        assert.deepEqual(await events(), ["ready", "module"]);
        const results = await page.evaluate(async ({ path, changed }) => {
            const { shell } = window.panelManager.getFocusedTerminalRuntime().terminal;
            const again = await shell.cmdNeplg2(["run", "-i", path]);
            shell.vfs.writeFile(path, changed);
            const newResult = await shell.cmdNeplg2(["run", "-i", path]);
            return [again, newResult];
        }, { path, changed: text(23) });
        assert.deepEqual(results, ["Program exited with code 17", "Program exited with code 23"]);
        assert.deepEqual(await events(), ["ready", "module", "module", "compile", "bytes"]);
    } finally {
        await page.evaluate(() => Reflect.get(window, "restoreWorkerPost")());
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
        runtime.closeGuiWebRuntimeHostFrameWindow({ windowId: 7 });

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
        runtime.closeGuiWebRuntimeHostFrameWindow({ windowId: 8 });
        return { size: [rect.width, rect.height], stable, minimized, restored, rgba };
    });
    assert.deepEqual(result, {
        size: [220, 142], stable: true, minimized: true, restored: true,
        rgba: [255, 0, 0, 255, 0, 0, 255, 255],
    });
}

async function checkCompactLayout(page: Page) {
    for (const width of [390, 764, 1024]) {
        await page.setViewportSize({ width, height: 720 });
        const positions = await page.evaluate(() => {
            const logo = document.querySelector(".logo")!.getBoundingClientRect();
            const link = document.querySelector(".header-link")!.getBoundingClientRect();
            const stop = document.querySelector("#stop-button")!.getBoundingClientRect();
            const header = document.querySelector(".app-header")!.getBoundingClientRect();
            const debug = document.querySelector(".gui-debug-toggle")!.getBoundingClientRect();
            const terminal = document.querySelector(".terminal-content")!.getBoundingClientRect();
            return [logo.right <= link.left || logo.bottom <= link.top, stop.right <= innerWidth,
                stop.bottom <= header.bottom, debug.top >= terminal.bottom];
        });
        assert.ok(positions.every(Boolean), JSON.stringify({ width, positions }));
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
    const server = serve(dist);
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
    await openPlayground(page, url);
    await t.test("input editing, history and reflow", () => editCommand(page));
    await t.test("frame size, focus, minimize, restore and partial redraw", () => checkGui(page));
    await t.test("header and terminal remain accessible at narrow widths", () => checkCompactLayout(page));
    await t.test("WASI stdin handles interactive lines, paste and EOF", () => checkRepl(page));
    await t.test("WASI exit status is distinct from a trap", () => checkCommandExit(page));
    await t.test("output and cursor match tmux", () => compareTerminal(page));
    await t.test("Run reuses a prepared unsaved edit and rejects stale code", () => checkPreparedRun(page));
    await t.test("overload diagnostics include the failing argument, declaration and help", () => checkOverloadDiagnostic(page));
    assert.deepEqual(errors, []);
});

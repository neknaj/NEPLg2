// 各サンプルの Wasm を一度だけ生成し、起動ごとに新しいインスタンスへ同じ入力列を渡す。
// 生成済みの Wasm を照合する場合は --wasm-prefix に gui_counter.wasm 等の直前までのパスを指定する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { pathToFileURL }: typeof import("node:url") = require("node:url");
const { WASI }: typeof import("node:wasi") = require("node:wasi");
const { candidateDistDirs } = require("./util_paths.js");
const { compilerSessionScope, findCompilerDistDir, loadCompilerFromDist } = require("./compiler_loader.js");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");
const { createGuiVideoMemoryFakeHost } = require("./gui_video_memory_fake_host.js");
const { loadGuiOffscreen, closeRequest } = require("./gui_offscreen.js");
const { verifyMandelbrot } = require("./gui_mandelbrot_replay.js");

const windows = {
    gui_calculator: 10,
    gui_scientific_calculator: 11,
    gui_life: 2,
    gui_paint: 12,
    gui_video_memory_rows: 1,
};
type Example = keyof typeof windows;
type Input =
    | { kind: "timeout" | "unsupported" | "invalid" }
    | { kind: "close" | "tick"; windowId: number }
    | { kind: "action"; windowId: number; actionId: number };
type Output = { kind: "frame"; frame: { windowId: number } }
    | { kind: "animation-timer"; windowId: number; timerId: number; intervalMs: number };
type Parse = (stdout: string) => Output[];

function videoHost() {
    return createGuiVideoMemoryFakeHost({
        width: 8, height: 2, slotCount: 2, windowId: windows.gui_video_memory_rows,
        title: "NEPLg2 Video Memory Rows",
        expectedRgbaRow: (y: number) => Array.from({ length: 8 }, (_, x) =>
            [24 + x * 18, 72 + y * 80, 120 + x * 7, 255]).flat(),
    });
}

function execute(
    program: WebAssembly.Module, name: Example | "gui_counter" | "gui_mandelbrot" | "gui_vertical_text" | "gui_breakout", events: Input[], argv: string[] = [],
    extraImports?: (getMemory: () => WebAssembly.Memory) => WebAssembly.Imports,
) {
    const wasi = new WASI({ version: "preview1", returnOnExit: true, args: [name, ...argv] });
    let memory: WebAssembly.Memory;
    let index = 0;
    const stdout: Buffer[] = [];
    const calls: string[] = [];
    const video = name === "gui_video_memory_rows" ? videoHost() : null;
    const host = video?.importsFactory({ getMemory: () => memory }).nepl_gui_web;
    const current = () => events[index - 1];
    const gui: Record<string, (...args: number[]) => number> = {
        ...host,
        wait_event_kind(ms) {
            assert.ok(ms > 0, "the event loop must block on an empty queue");
            assert.ok(index < events.length, "unexpected wait after the window closed");
            const event = events[index++];
            calls.push(event.kind);
            return { timeout: 0, action: 1, close: 5, tick: 6, unsupported: -1, invalid: -2 }[event.kind];
        },
        last_event_window_id() {
            const event = current();
            assert.ok("windowId" in event);
            return event.windowId;
        },
        last_event_action_id() {
            const event = current();
            assert.equal(event.kind, "action");
            return event.actionId;
        },
        last_event_point_x_milli: () => 0,
        last_event_point_y_milli: () => 0,
        last_event_window_kind: () => 4,
        last_event_window_width: () => 8,
        last_event_window_height: () => 2,
        last_event_timer_id: () => 1,
        last_event_timer_tick: () => 1,
    };
    if (host) {
        for (const [operation, label] of [
            ["video_memory_present_surface", "present"],
            ["video_memory_close_surface", "release"],
        ]) {
            gui[operation] = (...args) => {
                const status = host[operation](...args);
                assert.equal(status, 0, operation);
                calls.push(label);
                return status;
            };
        }
    }
    for (const item of WebAssembly.Module.imports(program)) {
        if (item.module === "nepl_gui_web") {
            gui[item.name] ??= () => assert.fail("unexpected call to " + item.name);
        }
    }
    const instance = new WebAssembly.Instance(program, {
        wasi_snapshot_preview1: {
            ...wasi.wasiImport,
            fd_read() { assert.fail("GUI lifetime must be independent of terminal input"); },
            fd_write(fd: number, vectors: number, count: number, written: number) {
                assert.equal(fd, 1);
                const view = new DataView(memory.buffer);
                let bytes = 0;
                for (let i = 0; i < count; i++) {
                    const start = view.getUint32(vectors + 8 * i, true);
                    const size = view.getUint32(vectors + 8 * i + 4, true);
                    stdout.push(Buffer.from(new Uint8Array(memory.buffer, start, size)));
                    bytes += size;
                }
                view.setUint32(written, bytes, true);
                return 0;
            },
        },
        nepl_gui_web: gui,
        ...extraImports?.(() => memory),
    });
    memory = instance.exports.memory as WebAssembly.Memory;
    const exit = wasi.start(instance);
    assert.equal(index, events.length, "execution ended before the final input");
    const text = Buffer.concat(stdout).toString("utf8");
    if (video && exit === 0) {
        video.verify({ ok: true, phase: "run", exit_code: exit, stdout: text, stderr: "" });
    }
    return { exit, text, calls };
}

function verify(program: WebAssembly.Module, name: Example, parse: Parse) {
    const windowId = windows[name];
    const close = { kind: "close", windowId } as const;
    const result = execute(program, name, [{ kind: "timeout" }, { kind: "close", windowId: windowId + 100 }, close]);
    assert.equal(result.exit, 0);
    if (name === "gui_video_memory_rows") {
        assert.deepEqual(result.calls, ["present", "timeout", "close", "close", "release"]);
        assert.deepEqual(execute(program, name, [], ["--once"]), { exit: 0, text: "", calls: ["present", "release"] });
        assert.deepEqual(execute(program, name, [{ kind: "invalid" }]), {
            exit: 1, text: "", calls: ["present", "invalid", "release"],
        });
        return;
    }
    const parts = parse(result.text);
    const animated = name === "gui_life";
    assert.deepEqual(parts.map(part => part.kind), animated ? ["frame", "animation-timer"] : ["frame"]);
    assert.equal(parts[0].kind, "frame");
    assert.equal(parts[0].frame.windowId, windowId);
    if (animated) {
        const action = { kind: "action", windowId, actionId: 2 } as const;
        const active = execute(program, name, [action, { kind: "tick", windowId }, action, close]);
        assert.equal(active.exit, 0);
        const series = parse(active.text);
        assert.deepEqual(series.map(part => part.kind), Array(4).fill(["frame", "animation-timer"]).flat());
        const interval = 250;
        assert.deepEqual(series.filter(part => part.kind === "animation-timer"),
            [0, interval, interval, 0].map(intervalMs => ({ kind: "animation-timer", timerId: 1, windowId, intervalMs })));
    }
}

type GuiSize = { width: number; height: number };
type GuiConnect = (context: { getMemory: () => WebAssembly.Memory }, observer: {
    open(id: number, size: GuiSize): void;
    wait(id: number, timeout: number, send: (event: unknown) => void): void;
    present(id: number, title: string, pixels: Uint8ClampedArray): void;
    close(id: number): void;
}) => WebAssembly.Imports;

// テストの座標は表示面を基準とする。画素への変換、領域の判定、押下と解放の照合は NEPL が行う。
function verifyCounter(program: WebAssembly.Module, connect: GuiConnect) {
    const imports = WebAssembly.Module.imports(program);
    assert.ok(imports.some(item => item.module === "nepl_gui"));
    assert.ok(!imports.some(item => item.module === "nepl_gui_web"));

    function counter(once: boolean) {
        let windowId = 0;
        let closed = false;
        const events: unknown[] = [];
        let waits = 0;
        const presentedAt: number[] = [];
        const frames: Buffer[] = [];
        const result = execute(program, "gui_counter", [], once ? ["--once"] : [], getMemory =>
            connect({ getMemory }, {
                open(id, size) {
                    assert.equal(windowId, 0);
                    assert.ok(id > 0);
                    windowId = id;
                    assert.deepEqual(size, { width: 220, height: 142 });
                    if (once) return;
                    const pointer = (pointerKind: "down" | "up" | "cancel", x = 220, y = 210) => ({
                        kind: "pointer", windowId, pointerId: 7, pointerKind,
                        button: pointerKind === "cancel" ? "none" : "primary",
                        point: { x, y }, displayMilli: { width: 440000, height: 284000 },
                    });
                    events.push(
                        null, closeRequest(id + 100, size),
                        pointer("down"), pointer("up", -1, -1),
                        pointer("down"), pointer("cancel"), pointer("up"),
                        pointer("down"), pointer("up"),
                        closeRequest(id, size),
                    );
                },
                wait(id, timeout, send) {
                    assert.equal(id, windowId);
                    assert.ok(!closed && timeout > 0);
                    assert.ok(waits < events.length, "unexpected wait after the last input");
                    const next = events[waits++];
                    if (next !== null) send(next);
                },
                present(id, title, pixels) {
                    assert.equal(id, windowId);
                    assert.ok(!closed);
                    assert.equal(title, "NEPLg2 Counter");
                    assert.equal(pixels.byteLength, 220 * 142 * 4);
                    assert.ok(pixels.every((value, index) => index % 4 !== 3 || value === 255));
                    frames.push(Buffer.from(pixels));
                    presentedAt.push(waits);
                },
                close(id) {
                    assert.equal(id, windowId);
                    assert.ok(!closed);
                    closed = true;
                },
            }));
        assert.equal(result.exit, 0);
        assert.equal(result.text, once ? "counter action = 1\ncounter value = 1\ncounter redraw target = 0\n" : "");
        assert.ok(closed);
        assert.equal(waits, events.length);
        assert.deepEqual(presentedAt, once ? [0] : [0, events.length - 1]);
        return frames;
    }

    const [initial, updated] = counter(false);
    const [once] = counter(true);
    assert.ok(!initial.equals(updated), "press and release must cause the displayed value to change");
    assert.ok(updated.equals(once), "interactive and --once drawing must produce identical pixels");
}

// 初期画面と同じ倍率になる縦長の配置では、各領域の移動前後で全画素を比較する。
function verifyBreakout(program: WebAssembly.Module, connect: GuiConnect) {
    const imports = WebAssembly.Module.imports(program);
    assert.ok(imports.some(item => item.module === "nepl_gui" && item.name === "window_transfer"));
    assert.ok(!imports.some(item => item.module === "nepl_gui_web"));
    const size = { width: 672, height: 512 };
    for (const once of [false, true]) {
        let windowId = 0;
        const calls: string[] = [];
        const result = execute(program, "gui_breakout", [], once ? ["--once"] : [], getMemory =>
            connect({ getMemory }, {
                open(id, initial) {
                    assert.equal(windowId, 0);
                    assert.deepEqual(initial, size);
                    windowId = id;
                    calls.push("open");
                },
                present(id, title, pixels) {
                    assert.equal(id, windowId);
                    assert.equal(title, "NEPLg2 Breakout");
                    assert.equal(pixels.byteLength, size.width * size.height * 4);
                    calls.push("present");
                },
                wait(id, timeout, send) {
                    assert.equal(id, windowId);
                    assert.ok(!once && timeout > 0 && calls.length < 4);
                    calls.push("wait");
                    if (calls.length === 4) send(closeRequest(id, size));
                },
                close(id) {
                    assert.equal(id, windowId);
                    calls.push("close");
                },
            }));
        assert.equal(result.exit, 0);
        assert.equal(result.text, once ? "breakout ball x = 322\nbreakout destroyed = 0\n" : "");
        assert.deepEqual(calls, once ? ["open", "present", "close"] : ["open", "present", "wait", "wait", "close"]);
    }
}

function verifyVerticalText(program: WebAssembly.Module, connect: GuiConnect) {
    const imports = WebAssembly.Module.imports(program);
    assert.ok(imports.some(item => item.module === "nepl_gui" && item.name === "window_transfer"));
    assert.ok(!imports.some(item => item.module === "nepl_gui_web"));

    function render(once: boolean) {
        let windowId = 0;
        let waits = 0;
        let closed = false;
        const events: unknown[] = [];
        const frames: Buffer[] = [];
        const presentedAt: number[] = [];
        const result = execute(program, "gui_vertical_text", [], once ? ["--once"] : [], getMemory =>
            connect({ getMemory }, {
                open(id, size) {
                    assert.equal(windowId, 0);
                    assert.ok(id > 0);
                    windowId = id;
                    assert.deepEqual(size, { width: 520, height: 292 });
                    if (once) return;
                    const resize = (width: number, height: number) => ({
                        kind: "window", windowKind: "resized", windowId: id, size: { width, height },
                    });
                    events.push(null, resize(1040, 584), resize(260, 146), resize(300, 584),
                        resize(300, 584), resize(1, 1), resize(520, 292), closeRequest(id, size));
                },
                wait(id, timeout, send) {
                    assert.equal(id, windowId);
                    assert.ok(!closed && timeout > 0 && waits < events.length);
                    const event = events[waits++];
                    if (event !== null) send(event);
                },
                present(id, title, pixels) {
                    assert.equal(id, windowId);
                    assert.equal(title, "星空観察会");
                    assert.ok(!closed);
                    frames.push(Buffer.from(pixels));
                    presentedAt.push(waits);
                },
                close(id) {
                    assert.equal(id, windowId);
                    assert.ok(!closed);
                    closed = true;
                },
            }));
        assert.equal(result.exit, 0);
        assert.equal(result.text, "");
        assert.ok(closed);
        assert.equal(waits, events.length);
        assert.deepEqual(presentedAt, once ? [0] : [0, 2, 3, 4, 6, 7]);
        return frames;
    }

    const [initial, larger, smaller, portrait, tiny, restored] = render(false);
    const [once] = render(true);
    assert.ok(initial.equals(once) && initial.equals(restored));
    assert.deepEqual([...tiny], [250, 244, 222, 255]);
    assert.equal(portrait.length, 300 * 584 * 4);
    for (let row = 0; row < 292; row++) {
        const left = initial.subarray(row * 520 * 4, (row * 520 + 300) * 4);
        const right = initial.subarray((row * 520 + 300) * 4, (row + 1) * 520 * 4);
        assert.ok(left.equals(portrait.subarray(row * 300 * 4, (row + 1) * 300 * 4)));
        const start = ((row + 292) * 300 + 40) * 4;
        assert.ok(right.equals(portrait.subarray(start, start + right.length)));
    }
    for (const [image, scale] of [[initial, 1], [larger, 2], [smaller, 0.5]] as const) {
        const width = 520 * scale;
        assert.equal(image.length, width * 292 * scale * 4);
        const ink = (left: number, top: number, right: number, bottom: number, background: number) => {
            for (let y = top * scale; y < bottom * scale; y++) {
                for (let x = left * scale; x < right * scale; x++) {
                    if (image[(y * width + x) * 4] !== background) return true;
                }
            }
            return false;
        };
        assert.ok(ink(30, 56, 220, 94, 17), "missing heading");
        assert.ok(ink(452, 44, 480, 240, 250), "missing right column");
        assert.ok(ink(424, 44, 452, 240, 250), "missing left column");
    }
}

test("GUI samples wait for their own window to close", async t => {
    const root = path.resolve(__dirname, "..");
    const selected = findCompilerDistDir(candidateDistDirs());
    assert.ok(selected, "Run trunk build or provide NEPL_DIST");
    const parserFile = path.join(selected.distDir, "dist_ts/gui-preview/stdout-protocol.js");
    const { GuiWebStdoutProtocolParser } = await import(pathToFileURL(parserFile).href);
    const parse: Parse = text => {
        const parser = new GuiWebStdoutProtocolParser();
        return [...parser.pushText(text), ...parser.flush()];
    };
    const option = process.argv.indexOf("--wasm-prefix");
    const prefix = option >= 0 ? process.argv[option + 1] : undefined;
    if (option >= 0) assert.ok(prefix, "missing --wasm-prefix path");
    const scope = prefix ? null : compilerSessionScope((await loadCompilerFromDist(selected.distDir)).api);
    try {
        const stdlib = scope && loadStdlibVfsFromFs(path.join(root, "stdlib"));
        const samples = ["gui_counter", "gui_mandelbrot", "gui_vertical_text", "gui_breakout", ...Object.keys(windows) as Example[]] as const;
        for (const name of samples) {
            await t.test(name, async () => {
                const file = "examples/" + name + ".nepl";
                const bytes = prefix ? fs.readFileSync(prefix + name + ".wasm") : scope.invoke(() =>
                    scope.session.compile_source_with_vfs_stdlib_and_profile_test_mode(
                        "/" + file, fs.readFileSync(path.join(root, file), "utf8"), {}, stdlib, "release", false,
                    ));
                const program = new WebAssembly.Module(Uint8Array.from(bytes));
                if (name === "gui_counter") verifyCounter(program, await loadGuiOffscreen(selected.distDir));
                else if (name === "gui_mandelbrot") verifyMandelbrot(program, await loadGuiOffscreen(selected.distDir), execute);
                else if (name === "gui_vertical_text") verifyVerticalText(program, await loadGuiOffscreen(selected.distDir));
                else if (name === "gui_breakout") verifyBreakout(program, await loadGuiOffscreen(selected.distDir));
                else verify(program, name, parse);
            });
        }
    } finally {
        scope?.free();
    }
});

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

const windows = {
    gui_counter: 3,
    gui_calculator: 10,
    gui_scientific_calculator: 11,
    gui_life: 2,
    gui_breakout: 13,
    gui_mandelbrot: 1,
    gui_paint: 12,
    gui_vertical_text: 1,
    gui_video_memory_rows: 1,
};
type Example = keyof typeof windows;
type Input =
    | { kind: "timeout" | "unsupported" | "invalid" }
    | { kind: "close" | "tick"; windowId: number }
    | { kind: "resize"; windowId: number; width: number; height: number }
    | { kind: "action"; windowId: number; actionId: number };
type Output = { kind: "frame"; frame: { windowId: number; width: number; height: number; commands: Array<{
    kind: "text-run"; origin: { x: number; y: number }; size: number; writingMode: string;
} | { kind: "fill-rect" | "rgba-row" }> } }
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

function execute(program: WebAssembly.Module, name: Example, events: Input[], argv: string[] = []) {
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
            return { timeout: 0, action: 1, close: 5, resize: 5, tick: 6, unsupported: -1, invalid: -2 }[event.kind];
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
        last_event_window_kind: () => current().kind === "resize" ? 1 : 4,
        last_event_window_width() {
            const event = current();
            return event.kind === "resize" ? event.width : 8;
        },
        last_event_window_height() {
            const event = current();
            return event.kind === "resize" ? event.height : 2;
        },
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
    const animated = name === "gui_life" || name === "gui_breakout";
    assert.deepEqual(parts.map(part => part.kind), animated ? ["frame", "animation-timer"] : ["frame"]);
    assert.equal(parts[0].kind, "frame");
    assert.equal(parts[0].frame.windowId, windowId);
    if (animated) {
        const action = { kind: "action", windowId, actionId: name === "gui_life" ? 2 : 4 } as const;
        const active = execute(program, name, [action, { kind: "tick", windowId }, action, close]);
        assert.equal(active.exit, 0);
        const series = parse(active.text);
        assert.deepEqual(series.map(part => part.kind), Array(4).fill(["frame", "animation-timer"]).flat());
        const interval = name === "gui_life" ? 250 : 33;
        assert.deepEqual(series.filter(part => part.kind === "animation-timer"),
            [0, interval, interval, 0].map(intervalMs => ({ kind: "animation-timer", timerId: 1, windowId, intervalMs })));
    } else if (name === "gui_counter") {
        const update = execute(program, name, [{ kind: "action", windowId, actionId: 1 }, close]);
        assert.equal(update.exit, 0);
        const frames = parse(update.text);
        assert.deepEqual(frames.map(part => part.kind), ["frame", "frame"]);
        assert.notDeepEqual(frames[0], frames[1]);
    } else if (name === "gui_vertical_text") {
        assert.deepEqual(execute(program, name, [], ["--once"]), { exit: 0, text: result.text, calls: [] });
        assert.equal(execute(program, name, [{ kind: "unsupported" }]).exit, 2);
        const resize = (width: number, height: number): Input => ({ kind: "resize", windowId, width, height });
        const changed = execute(program, name, [
            resize(1040, 584), resize(260, 146), resize(300, 584), resize(300, 584),
            resize(1, 1), resize(520, 292), close,
        ]);
        assert.equal(changed.exit, 0);
        const frames = parse(changed.text).map(item => {
            assert.equal(item.kind, "frame");
            return item.frame;
        });
        assert.deepEqual(frames.map(f => [f.width, f.height]), [
            [520, 292], [1040, 584], [260, 146], [300, 584], [1, 1], [520, 292],
        ]);
        const labels = frames.map(f => f.commands.filter(c => c.kind === "text-run"));
        assert.deepEqual(labels.map(row => row.length), [9, 9, 9, 9, 0, 9]);
        for (const [index, scale] of [[1, 2], [2, 0.5]]) {
            assert.deepEqual(labels[index], labels[0].map(label => ({
                ...label, size: label.size * scale,
                origin: { x: Math.round(label.origin.x * scale), y: Math.round(label.origin.y * scale) },
            })));
        }
        for (const label of labels[3]) {
            assert.equal(label.origin.y >= 292, label.writingMode === "vertical-rl");
        }
        assert.deepEqual(frames[0], frames.at(-1));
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
        for (const name of Object.keys(windows) as Example[]) {
            await t.test(name, () => {
                const file = "examples/" + name + ".nepl";
                const bytes = prefix ? fs.readFileSync(prefix + name + ".wasm") : scope.invoke(() =>
                    scope.session.compile_source_with_vfs_stdlib_and_profile_test_mode(
                        "/" + file, fs.readFileSync(path.join(root, file), "utf8"), {}, stdlib, "release", false,
                    ));
                verify(new WebAssembly.Module(Uint8Array.from(bytes)), name, parse);
            });
        }
    } finally {
        scope?.free();
    }
});

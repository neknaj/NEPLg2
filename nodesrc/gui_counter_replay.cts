// nepl-cli の counter_device_frames と同じ NEPL_GUI_COUNTER_WASM、
// NEPL_GUI_FONT_ROOT、NEPL_GUI_FRAME_DIR を指定し、Rust の検査後に実行する。
// NEPL_DIST は dist_ts と src/fonts を含む Web 配布物のディレクトリである。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { pathToFileURL }: typeof import("node:url") = require("node:url");
const { WASI }: typeof import("node:wasi") = require("node:wasi");
const { loadGuiOffscreen } = require("./gui_offscreen.js");

function required(name: string): string {
    const value = process.env[name];
    assert.ok(value, name + " is required after running counter_device_frames");
    return value;
}

// CLI が記録する入力は、各イベントにつきリトルエンディアンの i32 が 8 個である。
function readEvents(file: string): number[][] {
    const bytes = fs.readFileSync(file);
    assert.equal(bytes.length % 32, 0, "incomplete event record");
    const records: number[][] = [];
    for (let offset = 0; offset < bytes.length; offset += 32) {
        records.push(Array.from({ length: 8 }, (_, i) => bytes.readInt32LE(offset + i * 4)));
    }
    assert.equal(records.length, 26);
    assert.deepEqual(records.at(-1), [5, 4, 0, 0, 0, 0, 0, 0]);
    return records;
}

function compareFrame(index: number, pixels: Uint8ClampedArray, expected: Buffer) {
    const actual = Buffer.from(pixels.buffer, pixels.byteOffset, pixels.byteLength);
    assert.equal(expected.length, 220 * 142 * 4);
    assert.equal(actual.length, expected.length);
    if (actual.equals(expected)) return;
    const offset = actual.findIndex((byte, i) => byte !== expected[i]);
    const pixel = Math.floor(offset / 4);
    assert.fail(`frame ${index}, x=${pixel % 220}, y=${Math.floor(pixel / 220)}, ` +
        `${"RGBA"[offset % 4]}: CLI=${expected[offset]}, Web=${actual[offset]}`);
}

type Queue = typeof import("../web/src/gui-preview/shared-event-queue.js");
type Recording = { queue: Queue; events: number[][]; frames: Buffer[] };

// CLI の入力列を Web の機器へ渡す。形式変換はキュー転送の計測前に行う。
function webInput(queue: Queue, windowId: number, raw: number[]) {
    const [kind, subtype, first, second, x, y, width, height] = raw;
    if (kind === queue.GUI_WEB_EVENT_KIND_POINTER) {
        const pointer = queue.guiWebSharedPointerKindFromRaw(subtype);
        const button = queue.guiWebSharedPointerButtonFromRaw(second);
        assert.equal(pointer.kind, "ok");
        assert.equal(button.kind, "ok");
        return {
            kind: "pointer", windowId, pointerKind: pointer.value, pointerId: first, button: button.value,
            point: { x: x / 1000, y: y / 1000 }, displayMilli: { width, height },
        };
    }
    assert.equal(kind, queue.GUI_WEB_EVENT_KIND_WINDOW);
    const window = queue.guiWebSharedWindowKindFromRaw(subtype);
    assert.equal(window.kind, "ok");
    return { kind: "window", windowId, windowKind: window.value, size: { width: first, height: second } };
}

type Frame = {
    index: number;
    events: number;
    pixelsReady: number;
    transferMs: number;
    memoryBytes: number;
};

// 一回の起動ごとに WASI、共有キュー、Wasm メモリを初期化する。
// 画素を読み取れる時点で記録し、比較中にバッファの所有権を返さない。
function runCounter(program: WebAssembly.Module, connect: Awaited<ReturnType<typeof loadGuiOffscreen>>, recording: Recording) {
    const { events, queue, frames } = recording;
    const displays: Frame[] = [];
    const deliveries = events.map(() => ({ dispatch: 0, dequeue: 0, resume: 0, wait: 0 }));
    const resources: { name: string; frame: number; bytes: number; durationMs: number }[] = [];
    let memory: WebAssembly.Memory;
    let windowId = 0, sent = 0, transferStart = 0, openMs = 0;
    let closed = false;
    const init = performance.now();
    const wasi = new WASI({ version: "preview1", returnOnExit: true, args: ["test"], stdout: 2 });
    const { nepl_gui: io } = connect({ getMemory: () => memory }, {
        open(id: number, size: { width: number; height: number }) {
            assert.ok(id > 0 && windowId === 0);
            windowId = id;
            assert.deepEqual(size, { width: 220, height: 142 });
        },
        wait(id: number, timeout: number, send: (event: unknown) => void) {
            assert.ok(id === windowId && !closed && timeout > 0);
            assert.ok(sent < events.length, "unexpected wait after the close request");
            const input = webInput(queue, id, events[sent]);
            deliveries[sent++].dispatch = performance.now();
            send(input);
        },
        present(id: number, _title: string, pixels: Uint8ClampedArray) {
            const pixelsReady = performance.now();
            const index = displays.length;
            assert.ok(id === windowId && !closed);
            assert.ok(index < frames.length, "unexpected presentation");
            // 最初の取消と領域外での解放は無効である。その後は押下と解放の組ごとに 1 回描画する。
            assert.equal(sent, index === 0 ? 0 : 5 + 2 * index, "redraw after an unexpected event");
            compareFrame(index, pixels, frames[index]);
            displays.push({
                index, events: sent, pixelsReady, transferMs: pixelsReady - transferStart,
                memoryBytes: memory.buffer.byteLength,
            });
        },
        close(id: number) {
            assert.ok(id === windowId && !closed);
            closed = true;
        },
    });
    const imports = {
        wasi_snapshot_preview1: {
            ...wasi.wasiImport,
            fd_read() { assert.fail("GUI input must not read stdin"); },
        },
        nepl_gui: {
            ...io,
            resource_len(address: number, size: number) {
                const begin = performance.now();
                const bytes = io.resource_len(address, size);
                const durationMs = performance.now() - begin;
                assert.ok(bytes >= 0, "cannot acquire font resource");
                resources.push({ name: "resource_len", frame: displays.length, bytes, durationMs });
                return bytes;
            },
            resource_read(address: number, size: number, target: number, bytes: number) {
                const begin = performance.now();
                const result = io.resource_read(address, size, target, bytes);
                const durationMs = performance.now() - begin;
                assert.equal(result, 0, "cannot transfer font resource to Wasm");
                resources.push({ name: "resource_read", frame: displays.length, bytes, durationMs });
                return result;
            },
            window_open(width: number, height: number, title: number, size: number) {
                const begin = performance.now();
                const id = io.window_open(width, height, title, size);
                openMs += performance.now() - begin;
                return id;
            },
            window_present(id: number, w: number, h: number, stride: number, ptr: number, count: number) {
                transferStart = performance.now();
                return io.window_present(id, w, h, stride, ptr, count);
            },
            window_wait(id: number, timeout: number) {
                const arrived = performance.now();
                const index = sent;
                assert.ok(index < events.length, "unexpected wait after the close request");
                const delivery = deliveries[index];
                delivery.wait = arrived;
                const kind = io.window_wait(id, timeout);
                delivery.dequeue = performance.now();
                assert.equal(sent, index + 1);
                const raw = events[index];
                const expected = kind === queue.GUI_WEB_EVENT_KIND_POINTER ? [...raw, 220, 142] : raw.slice(0, 4);
                const fields = expected.slice(1).map((_, i) => io.event_field(i + 1));
                assert.deepEqual([kind, ...fields], expected, "input fields for event " + index);
                delivery.resume = performance.now();
                return kind;
            },
        },
    };
    const instantiating = performance.now();
    const instance = new WebAssembly.Instance(program, imports);
    memory = instance.exports.memory as WebAssembly.Memory;
    const started = performance.now();
    const exitCode = wasi.start(instance);
    assert.equal(exitCode, 0);
    assert.equal(sent, events.length);
    assert.equal(displays.length, frames.length);
    assert.ok(closed);

    const initial = displays[0];
    const redraws = displays.slice(1).map(frame => {
        const down = deliveries[frame.events - 2], up = deliveries[frame.events - 1];
        return {
            frame: frame.index, releaseEvent: frame.events - 1,
            downQueueMs: down.dequeue - down.dispatch, downToWaitMs: up.wait - down.resume,
            upQueueMs: up.dequeue - up.dispatch, upToPixelsMs: frame.pixelsReady - up.resume,
            transferMs: frame.transferMs, memoryBytes: frame.memoryBytes,
        };
    });
    return {
        hostSetupMs: instantiating - init, instantiateMs: started - instantiating,
        firstFrame: {
            startToPixelsMs: initial.pixelsReady - started,
            openMs, transferMs: initial.transferMs, memoryBytes: initial.memoryBytes,
        },
        resources, firstRedraw: redraws[0], repeatedRedraws: redraws.slice(1),
        verified: { events: sent, frames: displays.length, rgbaBytes: frames[0].length * displays.length, closed, exitCode },
    };
}

// 同じプロセスで再利用するのは配布書体とコンパイル済みの Module である。
// 書体と比較画像の照合用のファイル読込は、VFS の準備と Wasm の実行に含めない。
async function replayCounter(repetitions: number, wasmPath = required("NEPL_GUI_COUNTER_WASM")) {
    assert.ok(Number.isSafeInteger(repetitions) && repetitions >= 0, "repetitions must be a nonnegative integer");
    const distDir = process.env.NEPL_DIST ?? path.resolve(__dirname, "../web");
    const directory = required("NEPL_GUI_FRAME_DIR");
    const fontRoot = required("NEPL_GUI_FONT_ROOT");
    const fileReads: { url: string; bytes: number; durationMs: number }[] = [];
    let mounting = 0;
    const loading = performance.now();
    const connect = await loadGuiOffscreen(distDir, {
        beforeMount() { mounting = performance.now(); },
        fileRead(url: string, bytes: number, durationMs: number) {
            fileReads.push({ url, bytes, durationMs });
        },
    });
    const mounted = performance.now();
    assert.ok(mounting > 0 && fileReads.length > 0, "GUI host did not report loading its font resources");

    const built = (name: string) => import(pathToFileURL(path.join(distDir, "dist_ts", name + ".js")).href);
    const queue: Queue = await built("gui-preview/shared-event-queue");
    const { HACKGEN_CONSOLE_REGULAR_RESOURCE_PATH: font } = await built("gui-font/font-resource-vfs");
    const recording = {
        queue,
        events: readEvents(path.join(directory, "events.bin")),
        frames: Array.from({ length: 11 }, (_, i) => fs.readFileSync(path.join(directory, i + ".rgba"))),
    };
    const reading = performance.now();
    const bytes = fs.readFileSync(wasmPath);
    const compiling = performance.now();
    const program = new WebAssembly.Module(bytes);
    const compiled = performance.now();
    const first = runCounter(program, connect, recording);
    const repeated = Array.from({ length: repetitions }, () => runCounter(program, connect, recording));

    const cliFont = fs.realpathSync(path.join(fontRoot, font));
    const webFont = fs.realpathSync(path.join(distDir, "src", font));
    if (cliFont !== webFont) {
        assert.ok(fs.readFileSync(cliFont).equals(fs.readFileSync(webFont)), "CLI and Web fonts differ");
    }
    return {
        wasm: wasmPath, wasmBytes: bytes.byteLength, font, reference: directory,
        setup: {
            webImportsMs: mounting - loading, fontMountMs: mounted - mounting, fileReads,
            wasmReadMs: compiling - reading, wasmCompileMs: compiled - compiling,
        },
        first, repeated,
    };
}

module.exports = { replayCounter };

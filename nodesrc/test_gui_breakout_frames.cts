// NEPL_GUI_BREAKOUT_WASM に gui_breakout.wasm、NEPL_DIST に Web 配布物を指定する。
// 入力がない場合だけ仮想時計を待機期限まで進める。実機の描画速度は別途測定する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { WASI }: typeof import("node:wasi") = require("node:wasi");
const { loadGuiOffscreen, closeRequest } = require("./gui_offscreen.js");

type Size = { width: number; height: number };
type EventRecord = Record<string, unknown>;
type Frame = Size & { x: number; y: number; columns: number; rows: number; address: number; count: number };

test("Breakout keeps key, pointer and time input consistent across partial transfers and resize", async () => {
    const wasm = process.env.NEPL_GUI_BREAKOUT_WASM;
    assert.ok(wasm, "NEPL_GUI_BREAKOUT_WASM is required");
    const program = new WebAssembly.Module(fs.readFileSync(wasm));
    const connect = await loadGuiOffscreen(path.resolve(process.env.NEPL_DIST ?? "dist"));
    const wasi = new WASI({ version: "preview1", returnOnExit: true, args: ["gui_breakout"] });
    const initial = { width: 672, height: 512 };
    let memory: WebAssembly.Memory;
    let display = Buffer.alloc(0);
    let size = initial;
    let frame: Frame;
    let id = 0, elapsed = 0, frames = 0, partial = 0, lastTimeout = 0;
    let complete = false, closed = false;

    // 転送された範囲だけを更新し、ゲストが保持する画素面全体と照合する。
    function update(pixels: Uint8ClampedArray) {
        const { width, height, x, y, columns, rows, address, count } = frame;
        assert.equal(count, width * height * 4);
        assert.equal(pixels.byteLength, count);
        const source = Buffer.from(pixels.buffer, pixels.byteOffset, count);
        if (columns === width && rows === height) {
            size = { width, height };
            display = Buffer.from(source);
        } else {
            assert.deepEqual(size, { width, height });
            assert.ok(display.length > 0);
            for (let row = y; row < y + rows; row++) {
                const begin = (row * width + x) * 4;
                source.copy(display, begin, begin, begin + columns * 4);
            }
            partial++;
        }
        assert.ok(display.equals(Buffer.from(memory.buffer, address, count)), "missing damaged pixels on frame " + frames);
        frames++;
    }

    function paddleLeft() {
        const row = 64 + 372;
        const x = display.indexOf(Buffer.from([109, 244, 201, 255]), row * initial.width * 4);
        assert.ok(x >= 0 && x < (row + 1) * initial.width * 4, "left paddle cap is missing");
        return x / 4 - row * initial.width;
    }

    const key = (keyCode: number, keyboardKind = "down", modifierBits = 0) =>
        ({ kind: "keyboard", keyboardKind, keyCode, modifierBits, windowId: id });
    const windowEvent = (windowKind: string, dimensions = size) =>
        ({ kind: "window", windowKind, windowId: id, size: dimensions });
    const point = (pointerKind: string, x: number, y: number, pointerId = 1) =>
        ({ kind: "pointer", pointerKind, button: pointerKind === "move" ? "none" : "primary", pointerId,
            windowId: id, point: { x, y }, displayMilli: { width: size.width * 1000, height: size.height * 1000 } });

    function* scenario(): Generator<EventRecord | null, void> {
        assert.deepEqual(size, initial);
        assert.equal(frames, 1);
        const start = Buffer.from(display);
        const center = paddleLeft();
        assert.equal(center, 16 + 320 - 54);
        yield key(1004);
        yield null;
        assert.equal(paddleLeft(), center - 8);
        yield key(65);
        yield key(1004, "up");
        yield null;
        assert.equal(paddleLeft(), center - 16);
        yield key(68);
        assert.ok(lastTimeout > 1000, "opposite keys cancel while waiting for launch");
        yield key(65, "up");
        yield null;
        assert.equal(paddleLeft(), center - 8);
        yield key(68, "up");
        yield key(1003);
        yield null;
        yield key(1003, "up");
        assert.ok(start.equals(display));

        // キーの自動反復を抑えつつ、仮想時計の 1 秒間で 60 回だけ進める。
        yield key(32);
        yield key(32);
        yield key(32, "up");
        const launched = frames, origin = elapsed, before = partial;
        for (let i = 0; i < 60; i++) {
            assert.ok(lastTimeout === 16 || lastTimeout === 17);
            yield null;
        }
        assert.equal(elapsed - origin, 1000);
        assert.equal(frames - launched, 60);
        assert.equal(partial - before, 60);
        const afterOneSecond = Buffer.from(display);
        yield key(82);
        yield key(82, "up");
        yield key(32);
        yield key(32, "up");
        const continuous = frames;
        for (let i = 0; i < 500; i++) {
            elapsed += 2;
            yield point("move", 336, 330);
        }
        assert.equal(frames - continuous, 60, "continuous pointer events changed the number of ticks");
        assert.ok(afterOneSecond.equals(display), "continuous input changed the ball trajectory");
        yield key(1004);
        yield windowEvent("unfocused");
        assert.ok(lastTimeout > 1000);
        const paused = Buffer.from(display);
        yield windowEvent("focused");
        yield null;
        assert.ok(paused.equals(display));
        yield key(78);
        const stepped = Buffer.from(display);
        assert.ok(!paused.equals(stepped), "N must advance one step");
        yield key(78);
        yield key(78, "up");
        yield null;
        assert.ok(stepped.equals(display), "stepping must leave the game paused");
        yield key(80);
        yield key(80, "up");
        yield null;
        assert.equal(paddleLeft(), center, "focus loss must release held keys");
        yield key(82, "down", 4);
        yield key(82, "up", 4);
        assert.ok(!start.equals(display), "Control+R is not a game command");
        yield key(82);
        yield key(82, "up");
        assert.ok(start.equals(display));

        // 押下の取消、別ポインターによる解放、縮小、縦長表示、復帰を順に確認する。
        yield point("move", 176, 290);
        assert.equal(paddleLeft(), 176 - 54);
        yield point("down", 478, 32);
        yield point("up", 478, 32, 2);
        assert.ok(lastTimeout > 1000);
        yield point("cancel", 478, 32);
        yield point("up", 478, 32);
        assert.ok(lastTimeout > 1000);
        const moved = Buffer.from(display);
        yield windowEvent("resized", { width: 1, height: 1 });
        assert.deepEqual(size, { width: 1, height: 1 });
        yield windowEvent("resized", { width: 336, height: 480 });
        assert.deepEqual(size, { width: 336, height: 480 });
        const portrait = frames;
        yield windowEvent("resized");
        assert.equal(frames, portrait, "duplicate size must not redraw");
        yield windowEvent("resized", initial);
        assert.ok(moved.equals(display), "resize changed game state");
        yield windowEvent("resized", { width: 336, height: 480 });
        yield point("down", 84, 346);
        yield point("up", 84, 346);
        assert.ok(lastTimeout <= 17, "portrait launch control did not start physics");
        yield null;
        yield windowEvent("resized", initial);
        yield point("move", 510, 320);
        yield null;
        assert.equal(paddleLeft(), 510 - 54);
        yield key(13);
        yield key(13, "up");
        assert.ok(lastTimeout > 1000, "Enter did not pause");
        yield point("down", 323, 270);
        yield point("up", 323, 270);
        assert.ok(lastTimeout <= 17, "tap did not resume");
    }

    const events = scenario();
    const { nepl_gui: device } = connect({ getMemory: () => memory }, {
        now: () => elapsed,
        open(windowId: number, dimensions: Size) {
            assert.equal(id, 0);
            assert.deepEqual(dimensions, initial);
            id = windowId;
        },
        present(windowId: number, _title: string, pixels: Uint8ClampedArray) {
            assert.equal(windowId, id);
            update(pixels);
        },
        wait(windowId: number, timeout: number, send: (event: EventRecord) => void) {
            assert.equal(windowId, id);
            assert.ok(!complete, "wait after close");
            lastTimeout = timeout;
            const command = events.next();
            if (command.done) {
                complete = true;
                send(closeRequest(id, size));
            } else if (command.value === null) {
                elapsed += timeout;
            } else {
                send(command.value);
            }
        },
        close(windowId: number) {
            assert.equal(windowId, id);
            closed = true;
        },
    });
    const instance = new WebAssembly.Instance(program, {
        wasi_snapshot_preview1: wasi.wasiImport,
        nepl_gui: {
            ...device,
            window_transfer(windowId: number, width: number, height: number, stride: number, address: number,
                count: number, x: number, y: number, columns: number, rows: number) {
                frame = { width, height, address, count, x, y, columns, rows };
                return device.window_transfer(windowId, width, height, stride, address, count, x, y, columns, rows);
            },
        },
    });
    memory = instance.exports.memory as WebAssembly.Memory;
    assert.equal(wasi.start(instance), 0);
    assert.ok(complete && closed);
});

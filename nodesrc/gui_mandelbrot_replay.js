"use strict";

const assert = require("node:assert/strict");
const { closeRequest } = require("./gui_offscreen");
const { createExpectedMandelbrotRgbaRow } = require("./mandelbrot_expected_rows");

// 上限までの反復と色を独立に計算し、Preview の各セルを含む画像全域を検査する。
function checkImage(pixels, columns, rows, limit, cell = 1, controls = 72) {
    const stride = columns * cell * 4;
    assert.equal(pixels.byteLength, stride * (rows * cell + controls));
    const expectedRow = createExpectedMandelbrotRgbaRow(columns, rows, limit);
    const bytes = Buffer.from(pixels.buffer, pixels.byteOffset, pixels.byteLength);
    const scanline = Buffer.alloc(stride);
    for (let row = 0; row < rows; row++) {
        const samples = Buffer.from(expectedRow(row));
        if (cell === 1) samples.copy(scanline);
        else {
            for (let i = 0; i < columns; i++) {
                scanline.fill(samples.subarray(i * 4, i * 4 + 4), i * cell * 4, (i + 1) * cell * 4);
            }
        }
        for (let i = 0; i < cell; i++) {
            const begin = (row * cell + i) * stride;
            assert.ok(bytes.subarray(begin, begin + stride).equals(scanline), "RGBA mismatch in row " + row);
        }
    }
    for (let i = rows * cell * stride + 3; i < pixels.length; i += 4) {
        assert.equal(pixels[i], 255, "opaque controls");
    }
}

function verifyMandelbrot(program, connect, execute) {
    const imports = WebAssembly.Module.imports(program);
    assert.ok(imports.some(item => item.module === "nepl_gui" && item.name === "window_transfer"));
    assert.ok(imports.every(item => item.module !== "nepl_gui_web"));

    function run(argv, events, inspect) {
        let windowId, closed = false, waits = 0, frames = 0;
        const result = execute(program, "gui_mandelbrot", [], argv, getMemory =>
            connect({ getMemory }, {
                open(id, size) {
                    assert.equal(windowId, undefined);
                    assert.ok(id > 0);
                    windowId = id;
                    assert.deepEqual(size, argv.some(arg => arg.startsWith("--video-memory-"))
                        ? { width: 32, height: 18 } : { width: 384, height: 288 });
                },
                wait(id, timeout, send) {
                    assert.equal(id, windowId);
                    assert.ok(!closed && timeout > 0 && waits < events.length, "unexpected wait");
                    const event = events[waits++];
                    if (event) send({ ...event, windowId: id });
                },
                present(id, title, pixels, shape) {
                    assert.equal(id, windowId);
                    assert.ok(!closed);
                    assert.equal(pixels.length, shape.width * shape.height * 4);
                    inspect(frames++, waits, pixels, shape);
                },
                close(id) {
                    assert.equal(id, windowId);
                    assert.ok(!closed);
                    closed = true;
                },
            }));
        assert.equal(result.exit, 0);
        assert.equal(result.text, argv.includes("--once")
            ? "mandelbrot commands = 1\nmandelbrot inside = 332\nmandelbrot width = 384\nmandelbrot height = 216\n" : "");
        assert.ok(closed);
        assert.equal(waits, events.length);
        return frames;
    }

    const pointer = (pointerKind, x, y, width = 384, height = 288) => ({
        kind: "pointer", pointerKind, pointerId: 7,
        button: pointerKind === "cancel" ? "none" : "primary", point: { x, y },
        displayMilli: { width: width * 1000, height: height * 1000 },
    });
    const click = (...point) => [pointer("down", ...point), pointer("up", ...point)];
    const resized = (width, height) => ({ kind: "window", windowKind: "resized", size: { width, height } });
    const close = closeRequest(1, { width: 384, height: 288 });
    const preview = [48, 27, 24, 8];
    const detail = [1280, 648, 96];
    const hd = [1280, 648, 64];
    const events = [
        null, pointer("down", 292, 245), pointer("cancel", 292, 245),
        pointer("down", 292, 245), pointer("up", 178, 245),
        ...click(68, 245), ...click(292, 245),
        ...click(974, 678, 1280, 720), ...click(594, 678, 1280, 720),
        resized(192, 122), resized(192, 122),
        ...click(147, 78, 192, 122), ...click(220, 678, 1280, 720), close,
    ];
    const expected = [preview, detail, hd, [192, 50, 64], detail, preview];
    const presented = [];
    let first;
    assert.equal(run([], events, (index, waits, pixels, shape) => {
        assert.equal(shape.dirty.kind, "full");
        checkImage(pixels, ...expected[index]);
        if (!index) first = Buffer.from(pixels);
        if (index === expected.length - 1) assert.ok(first.equals(Buffer.from(pixels.buffer, pixels.byteOffset, pixels.byteLength)));
        presented.push(waits);
    }), expected.length);
    assert.deepEqual(presented, [0, 9, 13, 14, 17, 19]);
    assert.equal(run(["--once"], [], (_, _waits, pixels) => assert.ok(first.equals(Buffer.from(pixels.buffer, pixels.byteOffset, pixels.byteLength)))), 1);

    const video = [32, 18, 24, 1, 0];
    const resizedVideo = [128, 28, 64, 1, 0];
    for (const [option, input, sequence] of [
        ["--video-memory-once", [], [video]],
        ["--video-memory-resize-once", [resized(128, 100)], [video, resizedVideo]],
        ["--video-memory-loop", [resized(128, 100), close], [video, resizedVideo]],
        ["--video-memory-loop-test", Array(5).fill(null), [video]],
    ]) {
        assert.equal(run([option], input, (index, _waits, pixels, shape) => {
            assert.equal(shape.dirty.kind, "full");
            checkImage(pixels, ...sequence[index]);
        }), sequence.length);
    }

    const tick = timerId => ({ kind: "timer", timerId, tick: 1 });
    for (const [option, input] of [
        ["--video-memory-progressive-once", []],
        ["--video-memory-progressive-test", []],
        ["--video-memory-progressive-loop-test", [tick(2), tick(1), null, null, null, null]],
    ]) {
        const retained = Buffer.alloc(32 * 18 * 4);
        assert.equal(run([option], input, (index, waits, pixels, { dirty }) => {
            if (index === 0) {
                assert.equal(dirty.kind, "full");
                retained.set(pixels);
                return;
            }
            const y = 4 * (index - 1);
            const height = Math.min(4, 18 - y);
            assert.deepEqual(dirty, { kind: "rect", x: 0, y, width: 32, height });
            if (input.length) assert.equal(waits, index + 1);
            retained.set(pixels.subarray(y * 128, (y + height) * 128), y * 128);
        }), 6);
        checkImage(retained, ...video);
    }
}

module.exports = { verifyMandelbrot };

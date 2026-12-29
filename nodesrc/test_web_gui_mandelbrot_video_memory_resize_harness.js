#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { createGuiVideoMemoryFakeHost } = require("./gui_video_memory_fake_host");
const { createExpectedMandelbrotRgbaRow } = require("./mandelbrot_expected_rows");
const { runSingle } = require("./run_test");

const FIRST_WIDTH = 32;
const FIRST_HEIGHT = 18;
const FIRST_LIMIT = 24;
const RESIZED_WINDOW_WIDTH = 40;
const RESIZED_WINDOW_HEIGHT = 90;
const SECOND_WIDTH = 40;
const SECOND_HEIGHT = 18;
const SECOND_LIMIT = 64;

function readRepoFile(...parts) {
    return fs.readFileSync(path.resolve(__dirname, "..", ...parts), "utf8");
}

function sourceBetween(source, startNeedle, endNeedle) {
    const start = source.indexOf(startNeedle);
    const end = source.indexOf(endNeedle, start + startNeedle.length);
    assert.notEqual(start, -1, `missing start needle: ${startNeedle}`);
    assert.notEqual(end, -1, `missing end needle: ${endNeedle}`);
    return source.slice(start, end);
}

async function runWebGuiMandelbrotVideoMemoryResizeHarnessRegression() {
    const source = readRepoFile("tests", "fixtures", "gui_web_video_memory.nepl");
    assert.match(source, /--video-memory-resize-once/);
    assert.match(source, /fn mandelbrot_video_memory_open_rendered_surface/);
    assert.match(source, /fn mandelbrot_video_memory_close_and_open_next/);
    assert.match(source, /fn mandelbrot_video_memory_resize_once[\s\S]*gui_web_wait_event_result/);
    assert.match(source, /fn mandelbrot_video_memory_resize_once_event[\s\S]*WindowEventKind::Resized[\s\S]*mandelbrot_update_window[\s\S]*WindowEventKind::Focused:[\s\S]*WindowEventKind::Unfocused:[\s\S]*WindowEventKind::CloseRequested:/);

    const resizeSlice = sourceBetween(source, "fn mandelbrot_video_memory_resize_once_event", "fn mandelbrot_run_video_memory_once");
    assert.doesNotMatch(resizeSlice, /mandelbrot_present_frame|gui_web_stdout_|gui_web_stdout_frame|presentCommands|command-frame/);
    assert.doesNotMatch(resizeSlice, /gui_web_video_memory_write_frame_bytes/);

    const fakeHost = createGuiVideoMemoryFakeHost({
        windowId: 1,
        title: "NEPLg2 Mandelbrot Video Memory",
        surfaces: [
            {
                width: FIRST_WIDTH,
                height: FIRST_HEIGHT,
                slotCount: 2,
                windowId: 1,
                title: "NEPLg2 Mandelbrot Video Memory",
                surfaceId: 1201,
                frameId: 4501,
                expectedRgbaRow: createExpectedMandelbrotRgbaRow(FIRST_WIDTH, FIRST_HEIGHT, FIRST_LIMIT),
            },
            {
                width: SECOND_WIDTH,
                height: SECOND_HEIGHT,
                slotCount: 2,
                windowId: 1,
                title: "NEPLg2 Mandelbrot Video Memory",
                surfaceId: 1202,
                frameId: 4502,
                expectedRgbaRow: createExpectedMandelbrotRgbaRow(SECOND_WIDTH, SECOND_HEIGHT, SECOND_LIMIT),
            },
        ],
        events: [
            {
                kind: "window",
                windowKind: "resized",
                windowId: 1,
                width: RESIZED_WINDOW_WIDTH,
                height: RESIZED_WINDOW_HEIGHT,
            },
        ],
    });

    const result = await runSingle({
        id: "tests/fixtures/gui_web_video_memory.nepl/video-memory-resize-once",
        source,
        file: path.resolve(__dirname, "..", "tests", "fixtures", "gui_web_video_memory.nepl"),
        argv: ["--video-memory-resize-once"],
        distHint: path.resolve(__dirname, "..", "web", "dist"),
        forceStdlibVfs: true,
        runtimeImportsFactory: fakeHost.importsFactory,
    });
    fakeHost.verify(result);

    return {
        ok: true,
        checks: [
            "Mandelbrot video memory resize path waits for a typed GuiWebEvent",
            "Mandelbrot video memory resize path closes the old surface before creating the resized surface",
            "fake host validates both initial and resized RGBA8888 row payloads from Wasm memory",
            "resize harness does not use stdout, command-frame, write_slot_bytes, or TS simulation",
        ],
    };
}

if (require.main === module) {
    runWebGuiMandelbrotVideoMemoryResizeHarnessRegression().then((result) => {
        process.stdout.write(JSON.stringify(result, null, 2) + "\n");
    }).catch((error) => {
        console.error(error && error.stack ? error.stack : String(error));
        process.exit(1);
    });
}

module.exports = {
    runWebGuiMandelbrotVideoMemoryResizeHarnessRegression,
};

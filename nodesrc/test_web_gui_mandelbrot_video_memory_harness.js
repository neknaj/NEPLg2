#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { createGuiVideoMemoryFakeHost } = require("./gui_video_memory_fake_host");
const { createExpectedMandelbrotRgbaRow } = require("./mandelbrot_expected_rows");
const { runSingle } = require("./run_test");

const MANDELBROT_WIDTH = 32;
const MANDELBROT_HEIGHT = 18;
const MANDELBROT_ITERATION_LIMIT = 24;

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

async function runWebGuiMandelbrotVideoMemoryHarnessRegression() {
    const source = readRepoFile("tests", "fixtures", "gui_web_video_memory.nepl");
    assert.match(source, /--video-memory-once/);
    const example = readRepoFile("examples", "gui_mandelbrot.nepl");
    assert.match(example, /--test-video-memory-contract/);
    assert.match(example, /fn mandelbrot_video_memory_model[\s\S]*mandelbrot_model_new 32 18 1 24 MandelbrotMode::Preview/);
    assert.match(source, /gui_web_video_memory_create_surface/);
    assert.match(source, /gui_web_video_memory_write_rgba8888_row/);
    assert.match(source, /gui_web_video_memory_publish_full/);
    assert.match(source, /gui_web_video_memory_present_surface/);
    assert.match(source, /gui_web_video_memory_close_surface/);

    const videoMemorySlice = sourceBetween(source, "fn mandelbrot_push_rgba_byte", "fn mandelbrot_run_video_memory_once");
    assert.doesNotMatch(videoMemorySlice, /gui_web_stdout_/);
    assert.doesNotMatch(videoMemorySlice, /mandelbrot_present_frame/);

    const runSlice = sourceBetween(source, "fn mandelbrot_run_video_memory_once", "fn main %");
    assert.doesNotMatch(runSlice, /mandelbrot_run_once|mandelbrot_present_frame|gui_web_stdout_/);

    const fakeHost = createGuiVideoMemoryFakeHost({
        width: MANDELBROT_WIDTH,
        height: MANDELBROT_HEIGHT,
        slotCount: 2,
        windowId: 1,
        title: "NEPLg2 Mandelbrot Video Memory",
        expectedRgbaRow: createExpectedMandelbrotRgbaRow(MANDELBROT_WIDTH, MANDELBROT_HEIGHT, MANDELBROT_ITERATION_LIMIT),
    });
    const result = await runSingle({
        id: "tests/fixtures/gui_web_video_memory.nepl/video-memory-once",
        source,
        file: path.resolve(__dirname, "..", "tests", "fixtures", "gui_web_video_memory.nepl"),
        argv: ["--video-memory-once"],
        distHint: path.resolve(__dirname, "..", "web", "dist"),
        forceStdlibVfs: true,
        runtimeImportsFactory: fakeHost.importsFactory,
    });
    fakeHost.verify(result);
    return {
        ok: true,
        checks: [
            "Mandelbrot --video-memory-once executes the formal host import path",
            "Mandelbrot video memory path does not fallback to stdout transport",
            "fake host validates every RGBA8888 row from Wasm memory",
            "fake host validates publish/present/close ordering and post-close rejection",
        ],
    };
}

if (require.main === module) {
    runWebGuiMandelbrotVideoMemoryHarnessRegression().then((result) => {
        process.stdout.write(JSON.stringify(result, null, 2) + "\n");
    }).catch((error) => {
        console.error(error && error.stack ? error.stack : String(error));
        process.exit(1);
    });
}

module.exports = {
    runWebGuiMandelbrotVideoMemoryHarnessRegression,
};

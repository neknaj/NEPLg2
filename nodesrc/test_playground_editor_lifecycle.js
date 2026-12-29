#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { test } = require("node:test");
const { pathToFileURL } = require("node:url");
const vm = require("node:vm");

test("closing an editor releases its rendering, event listeners, observer and provider", async () => {
    const dist = path.join(__dirname, "../web/dist_ts");
    const { PlaygroundEditor } = await import(pathToFileURL(path.join(dist, "editor-core/browser-adapter.js")).href);
    const frames = new Map();
    const timers = new Set();
    const observers = new Set();
    let nextFrame = 0;
    const context = vm.createContext({
        window: new EventTarget(), document: new EventTarget(), AbortController, performance,
        requestAnimationFrame(callback) { frames.set(++nextFrame, callback); return nextFrame; },
        cancelAnimationFrame(id) { frames.delete(id); },
        clearTimeout(id) { timers.delete(id); },
        ResizeObserver: class {
            observe(element) { observers.add(element); this.element = element; }
            disconnect() { observers.delete(this.element); }
        },
    });
    for (const file of ["editor-utils", "editor-renderer", "editor-input-handler", "editor-dom-ui", "editor"]) {
        const filename = path.join(dist, "editor", file + ".js");
        vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
    }
    const CanvasEditor = vm.runInContext("CanvasEditor", context);
    function create() {
        const canvas = Object.assign(new EventTarget(), {
            getContext: () => ({ measureText: () => ({ width: 8 }) }),
            parentElement: {}, closest: () => null,
        });
        const editor = new CanvasEditor(canvas, new EventTarget(), {});
        const calls = { draw: 0, mouse: 0, blur: 0, dispose: 0 };
        editor.renderer.render = () => calls.draw++;
        editor.scheduleCursorDerivedHighlights = () => calls.mouse++;
        editor.blur = () => calls.blur++;
        timers.add(editor.inputHandler.hoverTimeout = {});
        timers.add(editor.cursorDerivedHighlightTimer = {});
        const provider = { dispose() { calls.dispose++; } };
        const view = Object.assign(Object.create(PlaygroundEditor.prototype), {
            inner: editor, providers: { nepl: provider },
        });
        return { view, calls };
    }
    const left = create();
    const right = create();
    const update = () => {
        for (const [id, draw] of [...frames]) {
            frames.delete(id);
            draw(performance.now() + 100 * id);
        }
        context.window.dispatchEvent(new Event("mouseup"));
        context.document.dispatchEvent(new Event("click"));
    };
    update();
    assert.deepEqual(left.calls, { draw: 1, mouse: 1, blur: 1, dispose: 0 });
    left.view.dispose();
    right.view.getRawEditor().scrollY++;
    update();
    assert.deepEqual(left.calls, { draw: 1, mouse: 1, blur: 1, dispose: 1 });
    assert.deepEqual(right.calls, { draw: 2, mouse: 2, blur: 2, dispose: 0 });
    assert.deepEqual([frames.size, timers.size, observers.size], [1, 2, 1]);
    right.view.dispose();
    assert.deepEqual([frames.size, timers.size, observers.size], [0, 0, 0]);
});

test("hover and cursor positions reuse the line index and visible rows", async () => {
    const dist = path.join(__dirname, "../web/dist_ts");
    const { PlaygroundEditor } = await import(pathToFileURL(path.join(dist, "editor-core/browser-adapter.js")).href);
    const context = vm.createContext({ window: {}, setTimeout() {}, clearTimeout() {} });
    for (const name of ["editor-utils", "editor-renderer", "editor-input-handler", "editor"]) {
        const filename = path.join(dist, "editor", name + ".js");
        vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
    }
    const { CanvasEditor, EditorRenderer, EditorUtils, EditorInputHandler } = vm.runInContext(
        "({ CanvasEditor, EditorRenderer, EditorUtils, EditorInputHandler })", context);
    const geom = { gutterWidth: 10, padding: 4, lineHeight: 10, h_width: 5, z_width: 10 };
    const editor = Object.assign(Object.create(CanvasEditor.prototype), {
        canvas: { height: 100, getBoundingClientRect: () => ({ top: 0, left: 0 }) },
        geom, text: "x\n".repeat(9999) + "😀", scrollX: 0, scrollY: 0, foldedLines: new Set(),
        domUI: { hidePopup() {} }, utils: new EditorUtils(geom),
    });
    editor.updateLines();
    editor.renderer = new EditorRenderer(editor);
    editor.renderer.recalculateLinePositions();
    const handler = new EditorInputHandler(editor);
    const hover = y => {
        handler.onMouseMove({ clientX: 22, clientY: y });
        return handler.lastHoverIndex;
    };
    assert.equal(hover(1), 1); // 上端の余白は先頭行
    let reads = 0;
    const count = { get(target, key) { reads++; return target[key]; } };
    editor.lines = new Proxy(editor.lines, count);
    editor.lineYPositions = new Proxy(editor.lineYPositions, count);
    editor.scrollY = 99990;
    assert.equal(hover(4), 20000);
    const view = Object.assign(Object.create(PlaygroundEditor.prototype), { inner: editor });
    const pos = view.getCursorPosition(20000);
    assert.equal(pos.row, 9999);
    assert.equal(pos.col, 2);
    assert.ok(reads < 16, String(reads));
    editor.foldedLines.add(0);
    editor.foldingRangeByStartLine.set(0, { startLine: 0, endLine: 9998 });
    editor.renderer.recalculateLinePositions();
    editor.scrollY = 0;
    assert.equal(hover(14), 20000);
    editor.foldingRangeByStartLine = new Map([[0, { startLine: 0, endLine: 9999 }]]);
    editor.renderer.recalculateLinePositions();
    assert.equal(hover(30), 1); // 非表示の最終行に入らない
});

test("a static editor repaints only when visible state changes", () => {
    const filename = path.join(__dirname, "../web/dist_ts/editor/editor-renderer.js");
    const fonts = new EventTarget();
    let callback, draws = 0, clock = 0;
    const context = vm.createContext({
        window: { devicePixelRatio: 1, document: { fonts } }, performance: { now: () => clock },
        requestAnimationFrame(fn) { callback = fn; return 1; },
        cancelAnimationFrame() { callback = null; },
    });
    vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
    const Renderer = vm.runInContext("EditorRenderer", context);
    const canvasFile = path.join(__dirname, "../web/dist_ts/editor/editor.js");
    vm.runInContext(fs.readFileSync(canvasFile, "utf8"), context, { filename: canvasFile });
    let width = 100, scale = 1;
    const editor = {
        canvas: Object.assign(new EventTarget(), {
            width: 100, height: 100, style: {},
            parentElement: { getBoundingClientRect: () => ({ width, height: 100 }) },
        }),
        resizeEditor: vm.runInContext("CanvasEditor.prototype.resizeEditor", context),
        ctx: { setTransform() { scale = 1; }, scale(x) { scale *= x; } },
        scrollToCursor() {}, font: "14px monospace",
        geom: { lineHeight: 10, padding: 0 }, lines: ["text"], foldedLines: new Set(),
        langConfig: {}, cursor: 0, isFocused: false, cursorBlinkState: false,
    };
    const renderer = editor.renderer = new Renderer(editor);
    renderer.render = () => { draws++; renderer.recalculateLinePositions(); };
    const advance = n => { for (let i = 0; i < n; i++) callback(clock += 20); };
    renderer.start();
    advance(100);
    assert.equal(draws, 1);
    // 同じフレーム内で幅が元に戻っても、キャンバスの内容は失われる。
    width = 50;
    editor.resizeEditor();
    width = 100;
    editor.resizeEditor();
    advance(2);
    assert.equal(draws, 2);
    context.window.devicePixelRatio = 2;
    editor.resizeEditor();
    advance(2);
    assert.equal(scale, 2);
    const changes = [
        () => { editor.lines = ["more"]; },
        () => { editor.tokensByLine = [[]]; },
        () => { editor.diagnosticsByLine = [[]]; },
        () => { editor.highlightedOccurrences = []; },
        () => { editor.bracketHighlights = []; },
        () => { editor.foldingRangeByStartLine = new Map(); },
        () => { editor.foldedLines.add(0); },
        () => { editor.foldedLines.clear(); },
        () => { editor.selectionEnd = 1; },
        () => { editor.cursor++; },
        () => { editor.isComposing = true; editor.compositionText = "日"; },
        () => { editor.compositionText = "日本"; },
        () => { editor.canvas.width++; },
        () => { fonts.dispatchEvent(new Event("loadingdone")); },
        () => {
            scale = 1;
            editor.ctx.font = "";
            editor.canvas.dispatchEvent(new Event("contextrestored"));
            assert.equal(scale, 2);
            assert.equal(editor.ctx.font, editor.font);
        },
    ];
    for (const change of changes) {
        const previous = draws;
        change();
        advance(3);
        assert.equal(draws, previous + 1, String(change));
    }
    editor.isFocused = editor.cursorBlinkState = true;
    renderer.lastBlinkTime = clock;
    advance(1);
    const focused = draws;
    advance(25);
    assert.equal(draws, focused + 1);
    assert.equal(editor.cursorBlinkState, false);
    renderer.dispose();
    assert.equal(callback, null);
});

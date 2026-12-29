"use strict";

const assert = require("node:assert/strict");
const path = require("node:path");
const fs = require("node:fs");
const vm = require("node:vm");
const { pathToFileURL } = require("node:url");

async function checkEditorUtf16() {
    const bridge = path.resolve(__dirname, "../web/dist_ts/editor-core/bridge.js");
    const { NEPLPlaygroundEditorCore: core } = await import(pathToFileURL(bridge).href);
    const context = vm.createContext({ window: { NEPLPlaygroundEditorCore: core } });
    for (const file of ["editor/editor", "editor/editor-input-handler", "language/neplg2/neplg2-provider"]) {
        const name = path.resolve(__dirname, "../web/dist_ts/" + file + ".js");
        vm.runInContext(fs.readFileSync(name, "utf8"), context, { filename: name });
    }
    const { CanvasEditor, EditorInputHandler, NEPLg2LanguageProvider } = vm.runInContext(
        "({ CanvasEditor, EditorInputHandler, NEPLg2LanguageProvider })", context);
    const provider = new NEPLg2LanguageProvider();
    const run = (source, start, ...commands) => core.runEditorCommandSequence([
        { kind: "set_cursor", cursor: start }, ...commands,
    ], source);
    const left = { kind: "move_cursor", direction: "left" };
    const right = { kind: "move_cursor", direction: "right" };
    const overwrite = { kind: "toggle_overwrite" };
    const insert = text => ({ kind: "insert_text", text });
    for (const symbol of ["😀", "𠮷"]) {
        const source = "A" + symbol + "B";
        provider.text = source;
        assert.equal((await provider.getNextWordBoundary(3, "left")).targetIndex, 1);
        assert.equal((await provider.getNextWordBoundary(1, "right")).targetIndex, 3);
        const editor = Object.assign(Object.create(CanvasEditor.prototype), run(source, 1, overwrite), {
            isEditable: true, scheduleCursorDerivedHighlights() {}, resetCursorBlink() {}, scrollToCursor() {},
        });
        const handler = new EditorInputHandler(editor);
        handler.onPaste({ preventDefault() {}, clipboardData: { getData: () => "雪" } });
        assert.equal(editor.text, "A雪B");
        assert.equal(editor.cursor, 2);
        editor.isOverwriteMode = false;
        handler.onPaste({ preventDefault() {}, clipboardData: { getData: () => "\r\n" + symbol } });
        assert.equal(editor.text, "A雪\n" + symbol + "B");
        assert.equal(editor.cursor, 5);
        assert.equal(editor.undoStack.length, 2);
        assert.equal(run(source, 1, right).cursor, 3);
        assert.equal(run(source, 3, left).cursor, 1);
        assert.equal(run(source, 2).cursor, 1);
        assert.equal(run(source, 1, { kind: "delete_forward" }).text, "AB");
        assert.equal(run(source, 3, { kind: "delete_backward" }).text, "AB");
        const selected = run(source, 3, { ...left, extendSelection: true });
        assert.equal(core.snapshotEditorRuntimeState(selected).selectedText, symbol);
        assert.equal(run(source, 1, overwrite, insert("雪")).text, "A雪B");
        assert.equal(run("A雪B", 1, overwrite, insert(symbol)).text, source);
        const writes = [overwrite, insert(symbol + "雪")];
        assert.equal(run("AxyZ", 1, ...writes).text, "A" + symbol + "雪Z");
        assert.equal(run("AxyZ", 1, ...writes, { kind: "undo" }).text, "AxyZ");
        assert.equal(run("AxyZ", 1, ...writes, { kind: "undo" }, { kind: "redo" }).cursor, 4);
        const down = { kind: "move_cursor_vertical", direction: "down" };
        assert.equal(run("ab\n" + source, 2, down).cursor, 4);
        assert.equal(run("ab\n" + source + "\nxy", 2, down, down).cursor, 10);
    }
}

module.exports = checkEditorUtf16;
if (require.main === module) checkEditorUtf16().catch(error => {
    console.error(error);
    process.exitCode = 1;
});

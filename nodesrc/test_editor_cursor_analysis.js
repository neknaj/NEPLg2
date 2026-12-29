"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

async function checkCursorAnalysis() {
    const timers = new Map();
    let id = 0;
    const context = {
        window: {},
        setTimeout(fn) { timers.set(++id, fn); return id; },
        clearTimeout(key) { timers.delete(key); },
    };
    const flush = async () => {
        for (const [id, fn] of [...timers]) {
            timers.delete(id);
            await fn();
        }
    };
    const file = path.resolve(__dirname, "../web/dist_ts/editor/editor.js");
    vm.runInNewContext(fs.readFileSync(file, "utf8") + "\nthis.Canvas = CanvasEditor;", context);
    const editor = Object.assign(Object.create(context.Canvas.prototype), {
        cursor: 1, selectionStart: 1, selectionEnd: 1, cursorDerivedHighlightVersion: 0,
        cursorDerivedHighlightTimer: null, domUI: { updateProblemsPanel() {}, hideCompletion() {} },
        rebuildLanguageRenderCaches() {},
    });
    let calls = 0;
    let respond;
    const provider = {
        onUpdate(fn) { this.publish = fn; },
        getOccurrences() { calls++; return [{ startIndex: 1, endIndex: 4 }]; },
        getBracketMatch() { return []; },
    };
    editor.registerLanguageProvider("neplg2", provider);

    // 解析がカーソル移動のタイマーより遅く終わる場合、カーソルを
    // 動かさなくても確定した版の参照を一度だけ強調する。
    const pending = { analysis: { isFresh: false } };
    const fresh = { analysis: { isFresh: true } };
    provider.publish(pending);
    editor.scheduleCursorDerivedHighlights();
    await flush();
    assert.equal(calls, 0);
    provider.publish(fresh);
    await flush();
    assert.equal(calls, 1);
    assert.equal(editor.highlightedOccurrences[0].endIndex, 4);
    provider.publish({ ...fresh, foldingRanges: [{ startLine: 0, endLine: 2 }] });
    await flush();
    assert.equal(calls, 1);

    // 先に解析が終わったときも照会を重複させない。
    provider.publish(pending);
    assert.equal(editor.highlightedOccurrences.length, 0);
    editor.scheduleCursorDerivedHighlights();
    provider.publish({ analysis: { isFresh: true } });
    await flush();
    assert.equal(calls, 2);

    // 別文書へ切り替えた後に以前の照会が戻る場合がある。
    provider.getOccurrences = () => new Promise(resolve => { respond = resolve; });
    editor.scheduleCursorDerivedHighlights();
    const previous = flush();
    provider.publish(pending);
    editor.scheduleCursorDerivedHighlights();
    respond([{ startIndex: 7, endIndex: 9 }]);
    await previous;
    assert.equal(editor.highlightedOccurrences.length, 0);
}

module.exports = checkCursorAnalysis;
if (require.main === module) checkCursorAnalysis().catch(error => {
    console.error(error);
    process.exitCode = 1;
});

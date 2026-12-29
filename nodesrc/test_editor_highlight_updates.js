"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const repo = path.resolve(__dirname, "..");
const read = (file) => fs.readFileSync(path.join(repo, file), "utf8");

function checkTokens(text, tokens) {
    let end = 0;
    for (const token of tokens) {
        assert.ok(token.startIndex >= end, JSON.stringify({ end, token }));
        assert.ok(token.startIndex < token.endIndex && token.endIndex <= text.length);
        end = token.endIndex;
    }
}

function assertType(text, tokens, word, expected, from = 0) {
    const start = text.indexOf(word, from);
    assert.notEqual(start, -1, word);
    const hits = tokens.filter(t => t.startIndex === start && t.endIndex === start + word.length);
    assert.equal(hits.length, 1, word);
    assert.equal(hits[0].type, expected, word);
}

function checkEdits(bridge) {
    const initial = [
        "pub #import \"core/result\" as @merge // value",
        "fn main %fn void i32 \\void:",
        "    let n 0x2A",
        "    let f 12.34",
        "    let c '雪'",
        "    let s \"😀\\\"//\" // tail",
        "    let x mlstr:",
        "        ##: https://example.test/\" // text",
        "    lib::run n |> finish @id",
    ].join("\r\n");
    const tokens = bridge.previewTokens(initial);
    checkTokens(initial, tokens);
    for (const [word, type] of [
        ["#import", "keyword"], ["@merge", "keyword"], ["// value", "comment"],
        ["main", "function"], ["void", "literal-void"], ["i32", "type"], ["0x2A", "literal-number"],
        ["12.34", "literal-number"], ["'雪'", "literal-char"], ["\"😀\\\"//\"", "literal-string"],
        ["// tail", "comment"], ["##: https://example.test/\" // text", "literal-string"],
        ["lib", "namespace"], ["::", "operator"], ["|>", "operator"], ["id", "function"],
    ]) {
        assertType(initial, tokens, word, type, word === "id" ? initial.lastIndexOf("@") : 0);
    }
    // 改行で二つの字句が一つになる場合や、編集中の引用符で行末まで
    // 字句の種類が変わる場合にも、変更した行の再計算と全文の結果が一致する。
    const edits = ["", "a", "//", "\n", "\r\n", "😀", "\"", "'\\''", "##:", "\n//: 問\n"];
    for (let pos = 0; pos <= initial.length; pos += 3) {
        for (const value of edits) {
            const next = initial.slice(0, pos) + value + initial.slice(pos + value.length % 4);
            const changed = bridge.previewTokens(next, initial, tokens);
            assert.deepEqual(changed, bridge.previewTokens(next), JSON.stringify({ pos, value }));
            assert.deepEqual(bridge.previewTokens(initial, next, changed), tokens);
        }
    }
    const middle = initial.replace("12.34", "22.22");
    const fixed = bridge.previewTokens(middle, initial, tokens);
    assert.equal(fixed[0], tokens[0]);
    assert.equal(fixed.at(-1), tokens.at(-1));
}

function checkLanguage(bridge) {
    const source = [
        "pub fn noshadow terminate %impure fn void never \\void:",
        "    #intrinsic \"unreachable\"",
        "fn read %fn i32 i32 \\x: x",
        "let value 0b101",
        "let octal 0o42",
        "let f %fn i32 i32 @read",
    ].join("\n");
    const tokens = bridge.previewTokens(source);
    checkTokens(source, tokens);
    for (const [word, type] of [
        ["noshadow", "keyword"], ["terminate", "function"], ["impure", "type-constructor"],
        ["never", "type"], ["#intrinsic", "keyword"], ["0b101", "literal-number"],
        ["0o42", "literal-number"], ["@", "keyword"],
    ]) assertType(source, tokens, word, type);
    assertType(source, tokens, "fn", "type-constructor", source.indexOf("impure"));
    assertType(source, tokens, "read", "function", source.indexOf("@"));
    for (const word of ["i8", "i16", "u16", "isize", "usize", "return", "break"]) {
        assertType(word, bridge.previewTokens(word), word, "variable");
    }

    const raw = [
        "#indent 2",
        "fn read %fn i32 i32 \\x:",
        "  #if[target=wasm]",
        "  #wasm:",
        "    local.get $x // input",
        "  #if[target=llvm]",
        "  #llvmir:",
        "    ret i32 %x",
        "fn next %fn void i32 \\void: 42",
    ].join("\n");
    const initial = bridge.previewTokens(raw);
    checkTokens(raw, initial);
    assertType(raw, initial, "local.get $x ", "default");
    assertType(raw, initial, "// input", "comment");
    assertType(raw, initial, "ret i32 %x", "default");
    assertType(raw, initial, "next", "function");
    for (const input of [
        raw.replace("#indent 2", "#indent 4"),
        raw.replace("    local.get", "  local.get"),
        raw.replace("  #wasm:", ""),
        raw.replace("#wasm", "block").replace("#llvmir", "block"),
    ]) {
        const edited = bridge.previewTokens(input, raw, initial);
        assert.deepEqual(edited, bridge.previewTokens(input));
        assert.deepEqual(bridge.previewTokens(raw, input, edited), initial);
    }
}

function checkOffsets(bridge) {
    const text = "😀😀a雪𐀀\nb😀𝄞c";
    let column = 0;
    let line = 0;
    let index = 0;
    let bytes = 0;
    for (const ch of text) {
        const end = index + ch.length;
        const byteEnd = bytes + Buffer.byteLength(ch);
        const expected = { startIndex: index, endIndex: end };
        const span = { start: bytes, end: byteEnd };
        assert.deepEqual(bridge.mapAnalysisSpanToTextRange(text, span), expected);
        const lineSpan = { start_line: line, start_col: column };
        if (ch === "\n") {
            line++;
            column = 0;
        } else {
            column++;
        }
        lineSpan.end_line = line;
        lineSpan.end_col = column;
        assert.deepEqual(bridge.mapAnalysisSpanToTextRange(text, lineSpan), expected);
        index = end;
        bytes = byteEnd;
    }

    // 型分類が欠ける字句は名前解決の結果で補う。各範囲について
    // 全解決結果を再検索せず、同じ行の先頭から列を数え直さないことも確かめる。
    const count = 256;
    const lineText = "a ".repeat(count);
    let lookups = 0;
    let reads = 0;
    const token_resolution = [];
    const tokens = [];
    for (let i = 0; i < count; i++) {
        token_resolution.push({
            get token_index() { lookups++; return i; },
            resolved_def_id: 1,
        });
        tokens.push({
            kind: "Ident", value: "a",
            span: { start_line: 0, start_col: i * 2, end_line: 0, end_col: i * 2 + 1 },
        });
    }
    const countedText = new String(lineText);
    countedText.codePointAt = i => { reads++; return lineText.codePointAt(i); };
    const payload = bridge.buildEditorUpdatePayloadFromAnalysis(countedText, {
        lex: { tokens },
        resolve: { definitions: [{ id: 1, kind: "fn" }] },
        semantics: { token_resolution },
    });
    assert.equal(payload.semanticHighlightTokens.length, count);
    assert.ok(payload.semanticHighlightTokens.every(t => t.type === "function"));
    assert.ok(lookups <= 2 * count, String(lookups));
    assert.ok(reads <= 2 * lineText.length, String(reads));
}


function checkRendering() {
    const context = { window: { devicePixelRatio: 1 } };
    vm.runInNewContext(read("web/dist_ts/editor/editor-utils.js") + "\nthis.Utils = EditorUtils;", context);
    vm.runInNewContext(read("web/dist_ts/editor/editor-renderer.js") + "\nthis.Renderer = EditorRenderer;", context);
    const glyphs = [];
    const underlines = [];
    const rects = [];
    const ctx = {
        save() {}, restore() {}, clearRect() {}, translate() {}, beginPath() {}, rect() {}, clip() {}, stroke() {},
        fillText(value, x) { if (x >= 10) glyphs.push([value, x, this.fillStyle]); },
        fillRect(x, y, w) { if (this.fillStyle === "selection") rects.push([x, w]); },
        moveTo(x) { underlines.push(x); },
        lineTo(x) { underlines.push(x); },
    };
    const geom = { h_width: 5, z_width: 10, padding: 0, gutterWidth: 10, lineHeight: 12 };
    const utils = new context.Utils(geom);
    const line = "A😀B";
    assert.equal(utils.measureText(line), 20);
    assert.equal(utils.getXFromCol(line, 3), 15);
    assert.equal(utils.getColFromX(line, 8), 1);
    assert.equal(utils.getNearestColFromX(line, 14), 3);
    const lines = Array(10000).fill("x");
    lines[0] = line;
    const editor = {
        ctx, geom, utils, lines, cursor: 1, isFocused: false, scrollX: 0, scrollY: 0,
        canvas: { height: 12, parentElement: { getBoundingClientRect: () => ({ width: 180, height: 12 }) } },
        isComposing: true, compositionText: "漢", foldedLines: new Set(), foldingRangeByStartLine: new Map(),
        colors: { selection: "selection", text: "plain", tokenColors: { keyword: "kw", function: "fn", string: "str" } },
        lineStartIndices: lines.map((_, i) => i ? 3 + i * 2 : 0),
        tokensByLine: [[
            { startCol: 0, endCol: 1, type: "keyword" },
            { startCol: 1, endCol: 3, type: "string" },
            { startCol: 3, endCol: 4, type: "function" },
        ]],
        diagnosticsByLine: [[{ startCol: 3, endCol: 4, severity: "error" }]],
        hasSelection: () => true, getSelectionRange: () => ({ start: 3, end: 4 }),
        indexToRowCol: () => ({ row: 0, col: 1 }),
        highlightedOccurrences: [], bracketHighlights: [], langConfig: {}, updateTextareaPosition() {},
    };
    const renderer = new context.Renderer(editor);
    renderer.render();
    assert.deepEqual(glyphs, [["A", 10, "kw"], ["漢", 15, "plain"], ["😀", 25, "str"], ["B", 35, "fn"]]);
    assert.deepEqual(underlines, [35, 40]);
    assert.deepEqual(rects, [[35, 5]]);
    // 画面外の行は再描画のたびに走査しない。折り畳みが変われば位置を引き直す。
    let reads = 0;
    const positions = new Proxy(editor.lineYPositions, { get(target, key) { reads++; return target[key]; } });
    editor.lineYPositions = positions;
    editor.isComposing = false;
    editor.scrollY = 12 * 9999;
    glyphs.length = 0;
    renderer.render();
    assert.deepEqual(glyphs, [["x", 10, "plain"]]);
    assert.equal(editor.lineYPositions, positions);
    assert.ok(reads <= 4, String(reads));
    editor.foldingRangeByStartLine.set(0, { startLine: 0, endLine: 9998 });
    editor.foldedLines.add(0);
    editor.scrollY = 12;
    glyphs.length = 0;
    renderer.render();
    assert.equal(editor.lineYPositions[9998], -1);
    assert.equal(editor.lineYPositions[9999], 12);
    assert.deepEqual(glyphs, [["x", 10, "plain"]]);
    editor.foldedLines.clear();
    renderer.render();
    assert.equal(editor.lineYPositions[9999], 12 * 9999);

    // 同じ名前の参照が多くても、文字ごとに参照一覧の先頭へ戻らない。
    editor.lines = ["x ".repeat(256)];
    editor.scrollY = 0;
    editor.lineStartIndices = [0];
    editor.hasSelection = () => false;
    editor.canvas.parentElement.getBoundingClientRect = () => ({ width: 3000, height: 12 });
    editor.colors.occurrenceHighlight = "occurrence";
    editor.colors.bracketHighlight = "bracket";
    const fills = [];
    ctx.fillRect = function(x) {
        if (this.fillStyle === "occurrence" || this.fillStyle === "bracket") fills.push([x, this.fillStyle]);
    };
    let starts = 0;
    editor.highlightedOccurrences = Array.from({ length: 256 }, (_, i) => ({
        get startIndex() { starts++; return i * 2; }, endIndex: i * 2 + 1,
    }));
    editor.bracketHighlights = [{ startIndex: 1, endIndex: 2 }, { startIndex: 511, endIndex: 512 }];
    renderer.render();
    assert.equal(fills.length, 258);
    assert.deepEqual(fills[1], [15, "bracket"]);
    assert.deepEqual(fills.at(-2), [2560, "occurrence"]);
    assert.deepEqual(fills.at(-1), [2565, "bracket"]);
    assert.ok(starts <= editor.lines[0].length, String(starts));
}

async function checkUpdates(bridge) {
    const timers = [];
    const workers = [];
    class Worker {
        constructor() { workers.push(this); }
        postMessage(request) { this.request = request; }
        terminate() {}
        respond(payload, snapshot = {}) {
            this.onmessage({ data: { type: "analysis-result", requestId: this.request.requestId, payload, ...snapshot } });
        }
    }
    const context = {
        window: {
            NEPLPlaygroundLanguageAnalysis: bridge,
            NEPLg2CompilerAssets: { moduleUrl: "compiler.js", wasmUrl: "compiler_bg.wasm" },
        },
        console, Worker,
        setTimeout(f) { timers.push(f); return timers.length - 1; },
        clearTimeout(i) { timers[i] = null; },
    };
    const startAnalysis = () => {
        const i = timers.findIndex(x => typeof x === "function");
        assert.ok(i >= 0);
        const run = timers[i];
        timers[i] = null;
        run();
        return workers.at(-1);
    };
    vm.runInNewContext(read("web/dist_ts/language/neplg2/neplg2-provider.js"), context);
    vm.runInNewContext(read("web/dist_ts/editor/editor.js") + "\nthis.Canvas = CanvasEditor;", context);
    const provider = new context.window.NEPLg2LanguageProvider();
    const editor = Object.assign(Object.create(context.Canvas.prototype), {
        text: "", foldedLines: new Set(), domUI: { updateProblemsPanel() {} },
        scheduleCursorDerivedHighlights() {}, scrollToCursor() {}, resetCursorBlink() {},
    });
    let rebuilds = 0;
    editor.rebuildLanguageRenderCaches = () => {
        rebuilds++;
        context.Canvas.prototype.rebuildLanguageRenderCaches.call(editor);
    };
    editor.registerLanguageProvider("neplg2", provider);
    const fib = read("examples/fib.nepl").replace(/\r\n/g, "\n");
    editor.replaceDocument({ path: "/examples/fib.nepl", text: fib, editable: true });
    assert.equal(workers.length, 0);
    assert.equal(rebuilds, 1, "a document replacement publishes its new text once");
    checkTokens(fib, editor.tokens);
    assertType(fib, editor.tokens, "//:", "doc-marker");
    assertType(fib, editor.tokens, "neplg2:test", "doc-key");
    assertType(fib, editor.tokens, "normalize_newlines", "doc-option");
    assertType(fib, editor.tokens, "#entry", "keyword");
    assertType(fib, editor.tokens, "main", "function", fib.indexOf("fn main"));
    assertType(fib, editor.tokens, "\"fib = \"", "literal-string");
    const stale = startAnalysis();

    const text = "#entry main\nlib::run // keep\n";
    editor.replaceDocument({ path: "/new.nepl", text, editable: true });
    assertType(text, editor.tokens, "// keep", "comment");
    stale.respond({ tokens: [{ startIndex: 0, endIndex: 3, type: "stale" }] });
    await Promise.resolve();
    assert.equal(provider.lastUpdatePayload.analysis.isFresh, false);
    assertType(text, editor.tokens, "#entry", "keyword");
    const active = startAnalysis();

    const lex = { tokens: [
        { kind: "DirEntry", span: { start: 7, end: 11 } },
        { kind: "Ident", value: "lib", span: { start: 12, end: 15 } },
        { kind: "PathSep", span: { start: 15, end: 17 } },
        { kind: "Ident", value: "run", span: { start: 17, end: 20 } },
    ] };
    const semantics = { token_classifications: [
        { token_index: 1, category: "namespace" },
        { token_index: 2, category: "operator" },
        { token_index: 3, category: "function" },
    ] };
    const resolve = { definitions: [{ id: 2, name: "run", kind: "fn", span: { file_path: "/def.nepl", start: 5, end: 8 } }] };
    semantics.token_resolution = [{ token_index: 3, name: "run", resolved_def_id: 2, candidate_def_ids: [2] }];
    const analysis = { lex, semantics, resolve };
    active.respond(bridge.buildEditorUpdatePayloadFromAnalysis(text, analysis), analysis);
    await Promise.resolve();
    assert.equal(provider.lastUpdatePayload.analysis.isFresh, true);
    checkTokens(text, editor.tokens);
    assertType(text, editor.tokens, "#entry", "keyword");
    assertType(text, editor.tokens, "// keep", "comment");
    assertType(text, editor.tokens, "lib", "namespace");
    assertType(text, editor.tokens, "run", "function");
    assert.deepEqual(Array.from(editor.tokensByLine[1], t => t.type), ["namespace", "operator", "function", "comment"]);

    assert.equal((await provider.getDefinitionCandidates(17))[0].filePath, "/def.nepl");
    assert.equal((await provider.getDefinitionLocation(17)).targetPath, "/def.nepl");
    const previous = provider.lastUpdatePayload;
    const renders = rebuilds;
    const structural = startAnalysis();
    assert.equal(structural.request.type, "parse");
    structural.onmessage({ data: {
        type: "structural-result", requestId: structural.request.requestId,
        module: { root: { kind: "Block", span: { start_line: 0, end_line: 2 }, items: [{ span: { start: 17, end: 28 } }] } },
    } });
    await Promise.resolve();
    assert.equal(editor.foldingRangeByStartLine.get(0).endLine, 2);
    assert.equal(rebuilds, renders);
    assert.equal(provider.lastUpdatePayload.tokens, previous.tokens);
    assert.equal(provider.lastUpdatePayload.diagnostics, previous.diagnostics);
    assert.match((await provider.getHoverInfo(17)).content, /expr: run/);
    assert.equal((await provider.getDefinitionLocation(17)).targetPath, "/def.nepl");

    // 本文が同じでも、別のファイルの定義表を再利用しない。
    editor.replaceDocument({ path: "/other.nepl", text, editable: true });
    assert.equal(await provider.getDefinitionLocation(17), null);
    const other = startAnalysis();
    const next = { ...analysis, resolve: { definitions: [
        { id: 2, name: "run", kind: "fn", span: { file_path: "/next.nepl", start: 15, end: 18 } },
    ] } };
    other.respond(bridge.buildEditorUpdatePayloadFromAnalysis(text, next), next);
    await Promise.resolve();
    assert.equal((await provider.getDefinitionLocation(17)).targetPath, "/next.nepl");

    const edited = text.replace("run", "changed").replace("// keep", "\"open");
    editor.applyResolvedEditorState({ text: edited });
    assert.equal(provider.lastUpdatePayload.analysis.isFresh, false);
    assert.equal(provider.lastUpdatePayload.semanticHighlightTokens.length, 0);
    assert.equal(provider.getTokenInsight(12), null);
    assertType(edited, editor.tokens, "\"open", "literal-string");
    assertType(edited, editor.tokens, "changed", "constant");
    const newWorker = startAnalysis();
    editor.registerLanguageProvider("other", { onUpdate() {} });
    newWorker.respond(bridge.buildEditorUpdatePayloadFromAnalysis(edited, {}));
    await Promise.resolve();
    assert.equal(editor.tokens.length, 0, "old providers must not overwrite another language");
}

module.exports = async function checkHighlightUpdates(bridge) {
    checkEdits(bridge);
    checkLanguage(bridge);
    checkOffsets(bridge);
    checkRendering();
    await checkUpdates(bridge);
    require("./test_editor_analysis_queries.js")(bridge);
    await require("./test_editor_utf16.js")();
};

// @ts-nocheck
"use strict";
/* https://github.com/bem130/editorsample */
/**
 * @typedef {object} Token - シンタックスハイライト用のトークン情報
 * @property {number} startIndex
 * @property {number} endIndex
 * @property {string} type - 'keyword', 'string', 'comment', 'function' など
 */
/**
 * @typedef {object} Diagnostic - 診断情報（エラーや警告）
 * @property {number} startIndex
 * @property {number} endIndex
 * @property {string} message
 * @property {'error' | 'warning'} severity
 */
/**
 * @typedef {object} HoverInfo - ホバー時に表示する情報
 * @property {string} content - 表示するテキスト
 * @property {number} startIndex
 * @property {number} endIndex
 */
/**
 * @typedef {object} DefinitionLocation - 定義位置情報
 * @property {number} targetIndex - ジャンプ先の文字インデックス
 */
/**
 * @typedef {object} CompletionItem - 補完候補の情報
 * @property {string} label - 候補リストに表示されるテキスト
 * @property {string} type - 'keyword', 'variable', 'function', 'snippet'など
 * @property {string} insertText - 実際に挿入されるテキスト
 * @property {{start:number,end:number}} [range] - 候補に対応する本文の置換範囲
 * @property {string} [detail] - 補完候補の追加情報
 */
/**
 * @typedef {object} LanguageConfiguration - 言語ごとの設定
 * @property {boolean} highlightWhitespace - 空白文字をハイライトするか
 * @property {boolean} highlightIndent - インデントをハイライトするか
 */
/**
 * @typedef {object} FoldingRange - 折り畳み範囲の情報
 * @property {number} startLine - 開始行番号 (0-indexed)
 * @property {number} endLine - 終了行番号 (0-indexed)
 * @property {string} placeholder - 折り畳み時に表示されるテキスト
 */
/**
 * Canvasベースのテキストエディタのコアクラス。
 * エディタの状態管理、コンポーネントの統括、および中心的なAPIを提供します。
 */
class CanvasEditor {
    constructor(canvas, textarea, domElements, options = {}) {
        console.log("[CanvasEditor] Initializing v2 (with setFontSize)");
        // Core components
        this.canvas = canvas;
        this.textarea = textarea;
        this.ctx = canvas.getContext('2d');
        this.scrollPort = options.scrollPort;
        this.scrollExtent = options.scrollExtent;
        // Options
        this.options = {
            autoRender: options.autoRender !== false,
            bindEvents: options.bindEvents !== false
        };
        // Geometry and Styling
        this.fontSize = options.fontSize || 14;
        this.fontFamily = options.fontFamily || '"HackGenConsoleNF", "JetBrains Mono", Consolas, monospace';
        this.font = `${this.fontSize}px ${this.fontFamily}`;
        // Initial measurement
        this.ctx.font = this.font;
        const metrics = this.ctx.measureText('M');
        const h_width = metrics.width;
        this.geom = {
            padding: 10,
            lineHeight: Math.round(this.fontSize * 1.4),
            gutterWidth: Math.round(h_width * 4.5),
            h_width: h_width,
            z_width: h_width * 2
        };
        this.setTheme(window.document?.documentElement?.dataset.theme === 'light');

        // Editor State
        this.text = '';
        this.lines = [];
        this.cursor = 0;
        this.selectionStart = 0;
        this.selectionEnd = 0;
        this.corePreferredCursorColumn = null;
        this.scrollX = 0;
        this.scrollY = 0;
        this.isFocused = false;
        this.isComposing = false;
        this.compositionText = '';
        this.cursorBlinkState = true;
        this.blinkInterval = 500;
        this.preferredCursorX = -1;
        this.isOverwriteMode = false;
        this.isEditable = true;
        this.visibleLines = 0;
        this.lineYPositions = [];
        this.lineStartIndices = [];

        // 言語機能の描画向けキャッシュ（行ごと）
        this.tokensByLine = [];
        this.diagnosticsByLine = [];
        this.foldingRangeByStartLine = new Map();
        this.undoStack = [];
        this.redoStack = [];
        this.foldedLines = new Set();
        // Language-related State
        this.languageProvider = null;
        this.tokens = [];
        this.diagnostics = [];
        this.langConfig = { highlightWhitespace: false, highlightIndent: false };
        this.highlightedOccurrences = [];
        this.bracketHighlights = [];
        this.foldingRanges = [];
        this.cursorDerivedHighlightTimer = null;
        this.cursorDerivedHighlightVersion = 0;
        this.completionVersion = 0;
        this.cursorDerivedHighlightDelayMs = 45;
        // Sub-components
        this.utils = new EditorUtils(this.geom);
        this.renderer = new EditorRenderer(this);
        this.inputHandler = new EditorInputHandler(this);
        this.domUI = new EditorDOMUI(this, domElements);
        this.onCursorChange = options.onCursorChange || null;
        this.onDefinitionNavigation = typeof options.onDefinitionNavigation === 'function'
            ? options.onDefinitionNavigation
            : null;
        this.init();
    }
    setTheme(light) {
        const colors = this.colors = {
            background: light ? '#fff' : '#000',
            text: light ? '#151515' : '#eee',
            cursor: light ? '#a64a00' : '#ffa500',
            selection: light ? '#cdeaff' : '#123345',
            occurrenceHighlight: light ? '#e2eff4' : '#1f3842',
            gutterBg: light ? '#f5f5f5' : '#0b0b0b',
            lineNumber: light ? '#595959' : '#aaa',
            lineNumberActive: light ? '#000' : '#fff',
            currentLine: light ? '#ccc' : '#444',
            imeUnderline: light ? '#005980' : '#9cdbff',
            trailingSpaceHighlight: light ? '#ffc8c8' : '#722323',
            fullWidthSpaceHighlight: light ? '#d7e7f1' : '#223549',
            tabHighlight: light ? '#d7e7f1' : '#223549',
            whitespaceHighlight: light ? '#606060' : '#999',
            indentHighlight1: light ? '#f5f5f5' : '#101010',
            indentHighlight2: light ? '#fafafa' : '#080808',
            diagnosticError: light ? '#a01620' : '#ff7676',
            diagnosticWarning: light ? '#895600' : '#ffd17d',
            tokenColors: light ? {
                'keyword': '#982745', 'string': '#914700', 'literal-string': '#914700',
                'literal-char': '#884310', 'comment': '#52655e',
                'function': '#755000', 'number': '#506500', 'literal-number': '#506500',
                'boolean': '#823716', 'literal-bool': '#823716',
                'literal-unit': '#852164', 'literal-void': '#852164',
                'operator': '#00616a', 'regex': '#804600', 'property': '#842241',
                'punctuation': '#474347', 'variable': '#085e73',
                'constant': '#19499b', 'namespace': '#424961', 'type': '#1d653b',
                'type-constructor': '#00562c', 'heading': '#a11d31', 'bold': '#724000',
                'italic': '#72147d', 'list': '#14636a', 'link': '#005980', 'inline-code': '#395918',
                'code-block': '#515860', 'default': '#151515',
                'doc-marker': '#497267', 'doc-key': '#085a69', 'doc-option': '#593997',
                'doc-string': '#785127', 'doc-ruby': '#765478', 'doc-code': '#295e42',
                'doc-list': '#006f65', 'doc-heading': '#124e45', 'doc-link': '#005980',
                'doc-keyword': '#8b324d', 'doc-type': '#16663a', 'doc-number': '#506500',
                'doc-function': '#765009',
            } : {
                'keyword': '#f3a2a6', 'string': '#f4bf8c', 'literal-string': '#f4bf8c',
                'literal-char': '#f6caa2', 'comment': '#8ea49b',
                'function': '#f4df9a', 'number': '#d7e99d', 'literal-number': '#d7e99d',
                'boolean': '#f4b99d', 'literal-bool': '#f4b99d',
                'literal-unit': '#f2add4', 'literal-void': '#f2add4',
                'operator': '#93d4dc', 'regex': '#e6ba87', 'property': '#e9a2a8',
                'punctuation': '#c9c0c8', 'variable': '#9ee4ec',
                'constant': '#a5c2ff', 'namespace': '#aeb8c7', 'type': '#c7ebcf',
                'type-constructor': '#84bf94',
                'heading': '#e06c75', 'bold': '#d19a66', 'italic': '#c678dd',
                'list': '#56b6c2', 'link': '#9cdbff', 'inline-code': '#98c379',
                'code-block': '#a1a8b1', 'default': '#ddd',
                'doc-marker': '#779789', 'doc-key': '#84c8ce', 'doc-option': '#c6a6da',
                'doc-string': '#cfb18c', 'doc-ruby': '#bda3c7', 'doc-code': '#a7d7ab',
                'doc-list': '#84c8bf', 'doc-heading': '#cde9e0', 'doc-link': '#91c6e2',
                'doc-keyword': '#da9fa7', 'doc-type': '#98cfb0', 'doc-number': '#bdce97',
                'doc-function': '#d8c590',
            },
        };
        colors.foldMarker = colors.lineNumberActive;
        colors.foldMarkerHover = colors.lineNumber;
        colors.bracketHighlight = colors.occurrenceHighlight;
    }
    init() {
        this.ctx.font = this.font;
        this.ctx.textBaseline = 'middle';
        this.geom.z_width = this.geom.h_width * 2;
        this.updateLines();
        if (this.options.bindEvents) {
            this.inputHandler.bindEvents();
        }
        if (this.options.autoRender) {
            this.renderer.start();
        }
    }
    dispose() {
        this.cursorDerivedHighlightVersion++;
        clearTimeout(this.cursorDerivedHighlightTimer);
        this.cursorDerivedHighlightTimer = null;
        this.completionVersion++;
        this.languageProvider = null;
        this.inputHandler.dispose();
        this.renderer.dispose();
    }
    registerLanguageProvider(languageId, provider) {
        this.languageProvider = provider;
        this.cursorAnalysis = null;
        let previousPayload = null;
        this.languageProvider.onUpdate((data) => {
            if (this.languageProvider !== provider) return;
            const hasAnalysisMetadata = data.analysis && typeof data.analysis === 'object';
            const canUseSemanticDerivedPayload = !hasAnalysisMetadata || data.analysis.isFresh === true;

            // 遅れて構文木が届いたときは、同じ解析結果に対する折り畳みだけを更新する。
            const unchanged = previousPayload?.analysis?.isFresh === true
                && previousPayload.analysis === data.analysis
                && previousPayload.tokens === data.tokens
                && previousPayload.semanticHighlightTokens === data.semanticHighlightTokens
                && previousPayload.diagnostics === data.diagnostics
                && previousPayload.config === data.config;
            previousPayload = data;
            if (!unchanged) {
                // 1) トークン/診断は「startIndex」でソートしておく（描画側での走査を単純化）
                const lexicalTokens = data.tokens || [];
                const semanticHighlightTokens = canUseSemanticDerivedPayload ? data.semanticHighlightTokens || [] : [];
                // 同じ字句範囲の表示は意味解析の分類で確定する。配色の優先順位には依存しない。
                if (hasAnalysisMetadata && window.NEPLPlaygroundLanguageAnalysis?.overlayTokens) {
                    this.tokens = window.NEPLPlaygroundLanguageAnalysis.overlayTokens(lexicalTokens, semanticHighlightTokens);
                } else {
                    this.tokens = lexicalTokens.concat(semanticHighlightTokens).sort((a, b) => a.startIndex - b.startIndex);
                }
                this.diagnostics = canUseSemanticDerivedPayload
                    ? (data.diagnostics || []).slice().sort((a, b) => a.startIndex - b.startIndex)
                    : [];
            }

            // 2) 折り畳み範囲
            this.foldingRanges = canUseSemanticDerivedPayload ? data.foldingRanges || [] : [];
            this.foldingRangeByStartLine = new Map();
            for (const r of this.foldingRanges) {
                this.foldingRangeByStartLine.set(r.startLine, r);
            }

            if (unchanged) return;

            // 暫定表示の間にカーソルのタイマーが終了することがある。
            // 新しい版が確定し、照会の予約がない場合だけ改めて予約する。
            this.cursorAnalysis = data.analysis;
            if (!canUseSemanticDerivedPayload) {
                this.highlightedOccurrences = [];
            } else if (hasAnalysisMetadata && this.cursorDerivedHighlightTimer === null
                && typeof provider.getOccurrences === 'function') {
                this.scheduleCursorDerivedHighlights(0);
            }

            // 3) 言語設定
            this.langConfig = { ...this.langConfig, ...data.config };

            // 4) 行ごとのセグメント（高速描画用）を再構築
            this.rebuildLanguageRenderCaches();

            this.domUI.updateProblemsPanel();
        });
        // Clear previous language-specific state
        this.tokens = [];
        this.diagnostics = [];
        this.foldingRanges = [];
        this.foldingRangeByStartLine = new Map();
        this.tokensByLine = [];
        this.diagnosticsByLine = [];
        this.langConfig = {};
        this.highlightedOccurrences = [];
        this.bracketHighlights = [];
        this.domUI.updateProblemsPanel();
    }
    /**
     * エディタのテキストコンテンツを完全に置き換え、状態をリセットします。
     * @param {string} text - 新しいテキストコンテンツ
     */
    setText(text) {
        this.applyResolvedEditorState({
            text,
            cursor: 0,
            selectionStart: 0,
            selectionEnd: 0,
        }, {
            clearHistory: true,
            clearFolds: true,
            resetScroll: true,
            clearDerivedHighlights: true,
            replaceDocumentText: true,
        });
    }
    /**
     * 言語プロバイダにテキストの更新を通知します。
     * @param {string} text - 更新されたテキスト
     */
    updateText(text) {
        if (this.languageProvider) {
            this.languageProvider.updateText(text === this.text ? this.text : this.normalizeEditorText(text));
        }
    }
    replaceDocumentText(text) {
        if (!this.languageProvider) {
            return;
        }
        const normalized = text === this.text ? this.text : this.normalizeEditorText(text);
        if (typeof this.languageProvider.replaceDocumentText === 'function') {
            this.languageProvider.replaceDocumentText(normalized);
            return;
        }
        this.languageProvider.updateText(normalized);
    }
    replaceDocument(document) {
        this.applyResolvedEditorState({
            text: document?.text,
            cursor: 0,
            selectionStart: 0,
            selectionEnd: 0,
        }, {
            clearHistory: true,
            clearFolds: true,
            resetScroll: true,
            clearDerivedHighlights: true,
            notifyProvider: false,
        });
        if (!this.languageProvider) {
            return;
        }
        if (typeof this.languageProvider.replaceDocument === 'function') {
            this.languageProvider.replaceDocument({
                path: document?.path ?? null,
                text: this.text,
                editable: document?.editable !== false,
            });
            return;
        }
        this.replaceDocumentText(this.text);
    }
    resizeEditor() {
        const container = this.canvas.parentElement;
        if (!container)
            return;
        const dpr = window.devicePixelRatio || 1;
        const rect = container.getBoundingClientRect();
        if (!rect.width || !rect.height) return;
        const newWidth = Math.round(rect.width * dpr);
        const newHeight = Math.round(rect.height * dpr);
        if (this.canvas.width === newWidth && this.canvas.height === newHeight && this.pixelRatio === dpr) {
            return;
        }
        this.pixelRatio = dpr;
        this.canvas.width = newWidth;
        this.canvas.height = newHeight;
        this.renderer.restoreContext();
        this.renderer.recalculateLinePositions();
        this.setScrollPosition?.(this.scrollX, this.scrollY);
    }
    setFontSize(size) {
        const { padding, lineHeight, h_width: oldWidth } = this.geom;
        const top = Math.max(0, this.scrollY - padding) / lineHeight;
        const left = Math.max(0, this.scrollX - padding) / oldWidth;
        this.fontSize = size;
        this.font = `${this.fontSize}px ${this.fontFamily}`;
        this.ctx.font = this.font;
        const metrics = this.ctx.measureText('M');
        const h_width = metrics.width;
        this.geom.h_width = h_width;
        this.geom.z_width = h_width * 2;
        this.geom.lineHeight = Math.round(this.fontSize * 1.4);
        this.geom.gutterWidth = Math.round(h_width * 4.5);
        this.utils.clearCache();
        this.renderer.recalculateLinePositions();
        this.setScrollPosition(left ? padding + left * h_width : this.scrollX,
            top ? padding + top * this.geom.lineHeight : this.scrollY);
        this.resizeEditor();
    }
    setFocusState(isFocused) {
        const nextFocused = Boolean(isFocused);
        this.isFocused = nextFocused;
        this.cursorBlinkState = nextFocused;
        if (nextFocused) {
            this.resetCursorBlink();
            return;
        }
        this.domUI.hidePopup();
        this.domUI.hideCompletion();
    }
    focus() {
        this.setFocusState(true);
        if (typeof document === 'undefined' || document.activeElement !== this.textarea) {
            this.textarea.focus({ preventScroll: true });
        }
    }
    blur() {
        this.setFocusState(false);
        if (typeof document !== 'undefined' && document.activeElement === this.textarea) {
            this.textarea.blur();
        }
    }
    setEditable(editable) {
        this.isEditable = Boolean(editable);
        this.textarea.readOnly = !this.isEditable;
        if (!this.isEditable) {
            this.domUI.hideCompletion();
        }
    }
    getEditable() {
        return this.isEditable;
    }
    normalizeEditorText(text) {
        return String(text ?? '').replace(/\r\n?/g, '\n');
    }
    getCoreBridge() {
        return typeof window !== 'undefined' ? window.NEPLPlaygroundEditorCore || null : null;
    }
    getCoreState() {
        return {
            text: this.text,
            cursor: this.cursor,
            selectionStart: this.selectionStart,
            selectionEnd: this.selectionEnd,
            preferredCursorColumn: this.corePreferredCursorColumn,
            isOverwriteMode: this.isOverwriteMode,
            undoStack: this.undoStack || [],
            redoStack: this.redoStack || [],
        };
    }
    applyResolvedEditorState(nextState, options = {}) {
        if (!nextState) {
            return false;
        }
        const normalizedText = nextState.text === this.text ? this.text : this.normalizeEditorText(nextState.text);
        const textChanged = normalizedText !== this.text;
        this.domUI?.hideCompletion?.();
        this.text = normalizedText;
        this.cursor = Math.max(0, Math.min(this.text.length, Number(nextState.cursor ?? 0)));
        this.selectionStart = Math.max(0, Math.min(this.text.length, Number(nextState.selectionStart ?? this.cursor)));
        this.selectionEnd = Math.max(0, Math.min(this.text.length, Number(nextState.selectionEnd ?? this.cursor)));
        this.corePreferredCursorColumn = Object.prototype.hasOwnProperty.call(nextState, 'preferredCursorColumn')
            ? nextState.preferredCursorColumn ?? null
            : null;
        if (Object.prototype.hasOwnProperty.call(nextState, 'isOverwriteMode')) {
            this.isOverwriteMode = Boolean(nextState.isOverwriteMode);
        }
        if (Array.isArray(nextState.undoStack)) {
            this.undoStack = nextState.undoStack;
        }
        if (Array.isArray(nextState.redoStack)) {
            this.redoStack = nextState.redoStack;
        }
        if (options.clearHistory) {
            this.undoStack = [];
            this.redoStack = [];
        }
        if (options.clearFolds) {
            this.foldedLines.clear();
        }
        if (options.resetScroll) {
            this.scrollX = 0;
            this.scrollY = 0;
        }
        if (options.resetPreferredCursorX !== false) {
            this.preferredCursorX = -1;
        }
        if (textChanged) {
            this.updateLines();
        }
        if (options.clearDerivedHighlights) {
            this.highlightedOccurrences = [];
            this.bracketHighlights = [];
        }
        if (options.revealCursor !== false) this.scrollToCursor();
        this.resetCursorBlink();
        if (textChanged && options.notifyProvider !== false) {
            if (options.replaceDocumentText) {
                this.replaceDocumentText(this.text);
            }
            else {
                this.updateText(this.text);
            }
        }
        this.scheduleCursorDerivedHighlights();
        if (this.onCursorChange) {
            this.onCursorChange(this.cursor);
        }
        return true;
    }
    replaceTextRange(start, end, replacement, selectionStart, selectionEnd, options = {}) {
        const rangeStart = Math.max(0, Math.min(this.text.length, Number(start ?? 0)));
        const rangeEnd = Math.max(rangeStart, Math.min(this.text.length, Number(end ?? rangeStart)));
        const normalizedReplacement = this.normalizeEditorText(replacement);
        if (options.recordHistory !== false) {
            this.recordHistory();
        }
        const nextText = this.text.slice(0, rangeStart) + normalizedReplacement + this.text.slice(rangeEnd);
        const fallbackCursor = rangeStart + normalizedReplacement.length;
        const nextSelectionStart = selectionStart ?? fallbackCursor;
        const nextSelectionEnd = selectionEnd ?? nextSelectionStart;
        return this.applyResolvedEditorState({
            text: nextText,
            cursor: nextSelectionEnd,
            selectionStart: nextSelectionStart,
            selectionEnd: nextSelectionEnd,
        }, options);
    }
    applyCoreRuntimeState(runtimeState) {
        return this.applyResolvedEditorState(runtimeState);
    }
    applyCoreStateCommand(command) {
        const bridge = this.getCoreBridge();
        if (!command || !command.kind || !bridge || typeof bridge.reduceEditorCommand !== 'function') {
            return false;
        }
        const nextState = bridge.reduceEditorCommand(this.getCoreState(), command);
        return this.applyCoreRuntimeState(nextState);
    }
    // --- Text and State Manipulation ---
    insertText(newText) {
        newText = this.normalizeEditorText(newText);
        const { start, end } = this.getSelectionRange();
        const replaceStart = this.hasSelection() ? start : this.cursor;
        const replaceEnd = this.hasSelection()
            ? end
            : (this.isOverwriteMode && this.cursor < this.text.length && newText !== '\n')
                ? Math.min(this.text.length, this.cursor + newText.length)
                : this.cursor;
        const nextCursor = replaceStart + newText.length;
        this.replaceTextRange(replaceStart, replaceEnd, newText, nextCursor, nextCursor);
    }
    deleteSelection(history = true) {
        if (history) {
            this.recordHistory();
        }
        if (!this.hasSelection())
            return;
        const { start, end } = this.getSelectionRange();
        this.replaceTextRange(start, end, '', start, start, { recordHistory: false });
    }
    setCursor(index, resetX = true) {
        this.domUI?.hideCompletion?.();
        this.cursor = Math.max(0, Math.min(this.text.length, index));
        if (resetX) {
            this.preferredCursorX = -1;
        }
        this.scrollToCursor();
        this.resetCursorBlink();
        this.scheduleCursorDerivedHighlights();
        if (this.onCursorChange)
            this.onCursorChange(this.cursor);
    }
    updateLines() {
        // 本文の改行は、編集状態を反映するときに LF に統一する。
        this.lines = this.text.split('\n');

        // 行の開始インデックス（文字インデックス→行/列変換や描画の高速化に使う）
        this.lineStartIndices = new Array(this.lines.length);
        let index = 0;
        for (let i = 0; i < this.lines.length; i++) {
            this.lineStartIndices[i] = index;
            index += this.lines[i].length + 1; // +1 は改行文字
        }

        // テキスト更新直後は言語側キャッシュが不整合になりやすいので一旦破棄
        this.tokensByLine = [];
        this.diagnosticsByLine = [];
        this.foldingRangeByStartLine = new Map();
    }

    /**
     * 文字インデックスを (row, col) に変換します（lineStartIndicesを使って二分探索）。
     * getPosFromIndex より高速で、長いファイルで効果が出ます。
     * @param {number} index - 文字インデックス
     * @returns {{row: number, col: number}} 行と列
     */
    indexToRowCol(index) {
        const starts = this.lineStartIndices;
        if (!starts || starts.length === 0) {
            return this.utils.getPosFromIndex(index, this.lines);
        }

        // upper_bound(starts, index) - 1
        let lo = 0;
        let hi = starts.length - 1;
        while (lo <= hi) {
            const mid = (lo + hi) >>> 1;
            if (starts[mid] <= index) {
                lo = mid + 1;
            }
            else {
                hi = mid - 1;
            }
        }
        const row = Math.max(0, lo - 1);
        const colRaw = index - starts[row];
        const col = Math.max(0, Math.min(this.lines[row].length, colRaw));
        return { row, col };
    }

    /**
     * 言語機能（トークン/診断）を行ごとのセグメントに変換し、描画を高速化します。
     * tokensByLine[row] = [{startCol, endCol, type}, ...]
     * diagnosticsByLine[row] = [{startCol, endCol, severity, message}, ...]
     */
    rebuildLanguageRenderCaches() {
        const lineCount = this.lines.length;

        const normalizeLineSegments = (segments, priority) => {
            if (segments.length < 2) return segments;
            const sorted = segments.sort((left, right) =>
                left.startCol - right.startCol ||
                left.endCol - right.endCol ||
                priority(left) - priority(right)
            );
            const normalized = [];
            for (const segment of sorted) {
                const startCol = Number(segment.startCol ?? 0);
                const endCol = Number(segment.endCol ?? startCol);
                if (!Number.isFinite(startCol) || !Number.isFinite(endCol) || endCol <= startCol) {
                    continue;
                }
                let nextStart = startCol;
                while (normalized.length > 0 && normalized[normalized.length - 1].endCol > nextStart) {
                    const previous = normalized[normalized.length - 1];
                    if (priority(previous) <= priority(segment)) {
                        nextStart = previous.endCol;
                        break;
                    }
                    if (previous.startCol >= nextStart) {
                        normalized.pop();
                        continue;
                    }
                    previous.endCol = nextStart;
                    if (previous.endCol <= previous.startCol) {
                        normalized.pop();
                        continue;
                    }
                    break;
                }
                if (endCol <= nextStart) {
                    continue;
                }
                const candidate = { ...segment, startCol: nextStart, endCol };
                const previous = normalized[normalized.length - 1];
                if (previous && previous.endCol === candidate.startCol && priority(previous) === priority(candidate)) {
                    const previousType = Object.prototype.hasOwnProperty.call(previous, 'type') ? previous.type : previous.severity;
                    const candidateType = Object.prototype.hasOwnProperty.call(candidate, 'type') ? candidate.type : candidate.severity;
                    const previousMessage = Object.prototype.hasOwnProperty.call(previous, 'message') ? previous.message : null;
                    const candidateMessage = Object.prototype.hasOwnProperty.call(candidate, 'message') ? candidate.message : null;
                    if (previousType === candidateType && previousMessage === candidateMessage) {
                        previous.endCol = candidate.endCol;
                        continue;
                    }
                }
                normalized.push(candidate);
            }
            return normalized;
        };

        const buildSegments = (items, build, priority) => {
            const out = Array.from({ length: lineCount }, () => []);
            for (const item of items) {
                const startRC = this.indexToRowCol(item.startIndex);
                const endRC = this.indexToRowCol(item.endIndex);

                for (let r = startRC.row; r <= endRC.row; r++) {
                    const lineLen = this.lines[r].length;
                    const startCol = (r === startRC.row) ? startRC.col : 0;
                    const endCol = (r === endRC.row) ? endRC.col : lineLen;

                    const s = Math.max(0, Math.min(lineLen, startCol));
                    const e = Math.max(0, Math.min(lineLen, endCol));

                    if (s < e) {
                        out[r].push(build(item, s, e));
                    }
                }
            }

            // 描画側で単純な前進走査をするためにソート
            for (let index = 0; index < out.length; index += 1) {
                out[index] = normalizeLineSegments(out[index], priority);
            }
            return out;
        };

        this.tokensByLine = buildSegments(this.tokens, (t, s, e) => ({
            startCol: s,
            endCol: e,
            type: t.type
        }), (segment) => {
            const order = {
                comment: 0,
                string: 1,
                'literal-string': 1,
                'literal-char': 1,
                function: 2,
                keyword: 3,
                number: 4,
                'literal-number': 4,
                boolean: 4,
                'literal-bool': 4,
                'literal-unit': 4,
                'literal-void': 4,
                operator: 5,
                punctuation: 6,
                variable: 7,
                constant: 7,
                namespace: 7,
                type: 7,
                'type-constructor': 7,
                default: 8,
            };
            return order[segment.type] ?? 100;
        });

        this.diagnosticsByLine = buildSegments(this.diagnostics, (d, s, e) => ({
            startCol: s,
            endCol: e,
            severity: d.severity,
            message: d.message
        }), (segment) => segment.severity === 'error' ? 0 : 1);
    }

    hasSelection() { return this.selectionStart !== this.selectionEnd; }
    getSelectionRange() { return { start: Math.min(this.selectionStart, this.selectionEnd), end: Math.max(this.selectionStart, this.selectionEnd) }; }
    // --- Cursor Movement Logic ---
    handleArrowKeys(e) {
        if (this.hasSelection() && !e.shiftKey) {
            const selection = this.getSelectionRange();
            switch (e.key) {
                case 'ArrowLeft':
                case 'ArrowUp':
                    this.setCursor(selection.start);
                    break;
                case 'ArrowRight':
                case 'ArrowDown':
                    this.setCursor(selection.end);
                    break;
            }
            this.selectionStart = this.selectionEnd = this.cursor;
            return;
        }
        switch (e.key) {
            case 'ArrowLeft':
                if (this.cursor > 0)
                    this.setCursor(this.cursor - 1);
                break;
            case 'ArrowRight':
                if (this.cursor < this.text.length)
                    this.setCursor(this.cursor + 1);
                break;
            case 'ArrowUp':
                this.moveCursorLine(-1);
                break;
            case 'ArrowDown':
                this.moveCursorLine(1);
                break;
        }
        if (!e.shiftKey) {
            this.selectionStart = this.selectionEnd = this.cursor;
        }
        else {
            this.selectionEnd = this.cursor;
        }
        this.scheduleCursorDerivedHighlights();
    }
    moveCursorLine(direction) {
        const { row, col } = this.utils.getPosFromIndex(this.cursor, this.lines);
        if (this.preferredCursorX < 0) {
            this.preferredCursorX = this.utils.getXFromCol(this.lines[row], col);
        }
        const newRow = Math.max(0, Math.min(this.lines.length - 1, row + direction));
        if (newRow === row) {
            this.setCursor(direction < 0 ? 0 : this.text.length);
            return;
        }
        const targetLine = this.lines[newRow];

        // O(n) の総当たりを避ける：prefix sum + 二分探索で列を推定
        const newCol = this.utils.getNearestColFromX(targetLine, this.preferredCursorX);

        // lineStartIndices があれば O(1) で行開始インデックスが取れる
        this.setCursor(this.lineStartIndices[newRow] + newCol, false);
    }
    handleHomeEndKeys(e) {
        const { row, col } = this.utils.getPosFromIndex(this.cursor, this.lines);
        const line = this.lines[row];
        let newCol = col;
        if (e.key === 'Home') {
            const indentEndCol = line.match(/^\s*/)[0].length;
            newCol = (col !== indentEndCol && indentEndCol !== line.length) ? indentEndCol : 0;
        }
        else {
            newCol = line.length;
        }
        this.setCursor(this.lineStartIndices[row] + newCol);
        if (!e.shiftKey) {
            this.selectionStart = this.selectionEnd = this.cursor;
        }
        else {
            this.selectionEnd = this.cursor;
        }
        this.scheduleCursorDerivedHighlights();
    }
    handlePageKeys(e) {
        const direction = e.key === 'PageUp' ? -1 : 1;
        const { row } = this.utils.getPosFromIndex(this.cursor, this.lines);
        if (this.preferredCursorX < 0) {
            const col = this.utils.getPosFromIndex(this.cursor, this.lines).col;
            this.preferredCursorX = this.utils.getXFromCol(this.lines[row], col);
        }
        const newRow = Math.max(0, Math.min(this.lines.length - 1, row + direction * this.visibleLines));
        const targetLine = this.lines[newRow];

        // O(n) の総当たりを避ける：prefix sum + 二分探索で列を推定
        const newCol = this.utils.getNearestColFromX(targetLine, this.preferredCursorX);

        // lineStartIndices があれば O(1) で行開始インデックスが取れる
        this.setCursor(this.lineStartIndices[newRow] + newCol, false);
        if (!e.shiftKey) {
            this.selectionStart = this.selectionEnd = this.cursor;
        }
        else {
            this.selectionEnd = this.cursor;
        }
        this.scheduleCursorDerivedHighlights();
    }
    // --- Feature Logic ---
    scheduleCursorDerivedHighlights(delay = this.cursorDerivedHighlightDelayMs) {
        this.cursorDerivedHighlightVersion += 1;
        const version = this.cursorDerivedHighlightVersion;
        if (this.cursorDerivedHighlightTimer !== null) {
            clearTimeout(this.cursorDerivedHighlightTimer);
            this.cursorDerivedHighlightTimer = null;
        }
        if (!this.languageProvider) {
            this.highlightedOccurrences = [];
            this.bracketHighlights = [];
            return;
        }
        this.cursorDerivedHighlightTimer = setTimeout(async () => {
            this.cursorDerivedHighlightTimer = null;
            if (version !== this.cursorDerivedHighlightVersion) {
                return;
            }
            if (!this.cursorAnalysis || this.cursorAnalysis.isFresh) {
                await this.updateOccurrencesHighlight();
            }
            if (version !== this.cursorDerivedHighlightVersion) {
                return;
            }
            await this.updateBracketMatching();
        }, Math.max(0, Number(delay) || 0));
    }
    async updateOccurrencesHighlight() {
        if (!this.languageProvider || this.hasSelection()) {
            if (this.highlightedOccurrences.length > 0)
                this.highlightedOccurrences = [];
            this.domUI.hideCompletion();
            return;
        }
        const { cursor, languageProvider, cursorAnalysis, cursorDerivedHighlightVersion } = this;
        const occurrences = await languageProvider.getOccurrences(cursor);
        if (cursor !== this.cursor || languageProvider !== this.languageProvider
            || cursorAnalysis !== this.cursorAnalysis || cursorDerivedHighlightVersion !== this.cursorDerivedHighlightVersion) {
            return;
        }
        this.highlightedOccurrences = (occurrences || []).slice().sort((a, b) => a.startIndex - b.startIndex);
    }
    async updateBracketMatching() {
        if (typeof this.languageProvider?.getBracketMatch !== 'function') {
            this.bracketHighlights = [];
            return;
        }
        const { cursor, languageProvider, cursorDerivedHighlightVersion } = this;
        const matches = await languageProvider.getBracketMatch(cursor);
        if (cursor !== this.cursor || languageProvider !== this.languageProvider
            || cursorDerivedHighlightVersion !== this.cursorDerivedHighlightVersion) {
            return;
        }
        this.bracketHighlights = (matches || []).slice().sort((a, b) => a.startIndex - b.startIndex);
    }
    // スクロール量と本文の寸法には CSS ピクセルを使う。端末の画素密度は
    // キャンバスの描画解像度にだけ反映する。
    setScrollPosition(x, y) {
        const port = this.scrollPort;
        if (port) {
            if (!port.clientWidth || !port.clientHeight) return;
            if (x !== port.scrollLeft) port.scrollLeft = x;
            if (y !== port.scrollTop) port.scrollTop = y;
            this.scrollX = port.scrollLeft;
            this.scrollY = port.scrollTop;
            return;
        }
        const { width, height } = this.canvas.parentElement.getBoundingClientRect();
        const layout = this.renderer.layout;
        this.scrollX = Math.max(0, Math.min(x, layout.width - width));
        this.scrollY = Math.max(0, Math.min(y, layout.totalHeight - height));
    }
    scrollToCursor() {
        this.renderer.recalculateLinePositions();
        const rect = this.canvas.parentElement.getBoundingClientRect();
        if (!rect.width || !rect.height) return;
        const { x, y } = this.utils.getCursorCoords(this.cursor, this.lines, this.lineYPositions, this.indexToRowCol(this.cursor));
        if (y < 0) return;
        const { gutterWidth, padding, lineHeight } = this.geom;
        let left = this.scrollX, top = this.scrollY;
        if (y < top) top = y - padding;
        else if (y + lineHeight > top + rect.height) top = y + lineHeight + padding - rect.height;
        if (x < left + gutterWidth) left = x - gutterWidth - padding;
        else if (x >= left + rect.width - padding) left = x - rect.width + padding;
        this.setScrollPosition(left, top);
    }
    resetCursorBlink() { this.cursorBlinkState = true; this.renderer.lastBlinkTime = performance.now(); }
    updateTextareaPosition() {
        if (!this.isFocused)
            return;
        const coords = this.utils.getCursorCoords(this.cursor, this.lines, this.lineYPositions, this.indexToRowCol(this.cursor));
        if (coords.y < 0)
            return; // Cursor is in folded code, hide textarea
        const { width, height } = this.canvas.parentElement.getBoundingClientRect();
        const relativeX = Math.max(0, Math.min(width - 1, coords.x - this.scrollX));
        const relativeY = Math.max(0, Math.min(height - this.geom.lineHeight, coords.y - this.scrollY));
        this.textarea.style.left = `${relativeX}px`;
        this.textarea.style.top = `${relativeY}px`;
        this.textarea.style.height = `${this.geom.lineHeight}px`;
        this.textarea.style.lineHeight = `${this.geom.lineHeight}px`;
        this.textarea.style.font = this.font;
        if (this.domUI.isCompletionVisible) {
            const list = this.domUI.completionList;
            const below = relativeY + this.geom.lineHeight;
            const space = height - below;
            const above = space < Math.min(list.scrollHeight, 280) && relativeY > space;
            list.style.maxHeight = Math.max(0, Math.min(280, above ? relativeY : space)) + 'px';
            list.style.left = Math.max(0, Math.min(relativeX, width - list.offsetWidth)) + 'px';
            list.style.top = (above ? relativeY - list.offsetHeight : below) + 'px';
        }
    }
    // --- Undo/Redo ---
    recordHistory() {
        this.redoStack = [];
        const state = { text: this.text, cursor: this.cursor, selectionStart: this.selectionStart, selectionEnd: this.selectionEnd };
        const lastState = this.undoStack[this.undoStack.length - 1];
        if (lastState && lastState.text === state.text && lastState.cursor === state.cursor)
            return;
        this.undoStack.push(state);
        if (this.undoStack.length > 100)
            this.undoStack.shift();
    }
    applyState(state) {
        if (!state)
            return;
        this.applyResolvedEditorState({
            text: state.text,
            cursor: state.cursor,
            selectionStart: state.selectionStart,
            selectionEnd: state.selectionEnd,
        }, {
            clearDerivedHighlights: true,
        });
    }
    undo() {
        if (this.undoStack.length === 0)
            return;
        const currentState = { text: this.text, cursor: this.cursor, selectionStart: this.selectionStart, selectionEnd: this.selectionEnd };
        this.redoStack.push(currentState);
        const prevState = this.undoStack.pop();
        this.applyState(prevState);
    }
    redo() {
        if (this.redoStack.length === 0)
            return;
        const currentState = { text: this.text, cursor: this.cursor, selectionStart: this.selectionStart, selectionEnd: this.selectionEnd };
        this.undoStack.push(currentState);
        const nextState = this.redoStack.pop();
        this.applyState(nextState);
    }
    // --- Language-Specific Actions ---
    async handleEnterKey() {
        if (this.languageProvider) {
            const { start } = this.getSelectionRange();
            const result = await this.languageProvider.getIndentation(start);
            if (result && result.textToInsert !== undefined && result.cursorOffset !== undefined) {
                this.replaceSelectionAndSetCursor(result.textToInsert, result.cursorOffset);
                return;
            }
        }
        // Fallback for simple indentation
        const { row } = this.utils.getPosFromIndex(this.cursor, this.lines);
        const currentIndent = this.lines[row].match(/^\s*/)[0];
        this.insertText('\n' + currentIndent);
    }
    replaceSelectionAndSetCursor(text, cursorOffsetFromStart) {
        const { start, end } = this.getSelectionRange();
        const newCursorPos = start + cursorOffsetFromStart;
        this.replaceTextRange(start, end, text, newCursorPos, newCursorPos);
    }
    applyTextEdit(newText, newSelectionStart, newSelectionEnd) {
        this.recordHistory();
        this.applyResolvedEditorState({
            text: newText,
            cursor: newSelectionEnd,
            selectionStart: newSelectionStart,
            selectionEnd: newSelectionEnd,
        }, {
            resetPreferredCursorX: false,
        });
    }
    toggleFold(startLine) {
        if (this.foldedLines.has(startLine)) {
            this.foldedLines.delete(startLine);
        }
        else {
            this.foldedLines.add(startLine);
            const { row } = this.utils.getPosFromIndex(this.cursor, this.lines);
            const range = this.foldingRanges.find(r => r.startLine === startLine);
            if (range && row > range.startLine && row <= range.endLine) {
                this.setCursor(this.lineStartIndices[range.startLine]);
                this.selectionStart = this.selectionEnd = this.cursor;
            }
        }
    }
    async triggerCompletion() {
        const provider = this.languageProvider;
        this.domUI.hideCompletion();
        if (!provider || !this.isFocused || this.isComposing || !this.isEditable || this.hasSelection()) return;
        const version = this.completionVersion;
        const { text, cursor } = this;
        const suggestions = await provider.getCompletions(cursor, { automatic: true });
        if (version !== this.completionVersion || this.languageProvider !== provider
            || this.text !== text || this.cursor !== cursor || this.hasSelection()
            || !this.isFocused || this.isComposing || !this.isEditable) return;
        if (suggestions?.length) this.domUI.showCompletion(suggestions);
    }
    acceptCompletion() {
        const selected = this.domUI.completionSuggestions[this.domUI.selectedSuggestionIndex];
        this.domUI.hideCompletion();
        if (!selected || !this.isEditable || this.isComposing || this.hasSelection()) return;
        let startIndex = selected.range?.start ?? this.cursor;
        const endIndex = selected.range?.end ?? this.cursor;
        if (selected.range) {
            if (!Number.isInteger(startIndex) || !Number.isInteger(endIndex)
                || startIndex < 0 || startIndex > this.cursor || endIndex < this.cursor
                || endIndex > this.text.length) return;
        } else {
            // 置換範囲を指定しない言語では、直前の識別子を補完する。
            while (startIndex > 0 && /[\w$]/.test(this.text[startIndex - 1])) startIndex--;
        }
        const rawInsertText = selected.insertText || selected.label;
        const cursorPlaceholder = '$0';
        const placeholderIndex = rawInsertText.indexOf(cursorPlaceholder);
        const finalInsertText = placeholderIndex !== -1 ? rawInsertText.replace(cursorPlaceholder, '') : rawInsertText;
        const finalCursorOffset = placeholderIndex !== -1 ? placeholderIndex : rawInsertText.length;
        const newCursorPos = startIndex + finalCursorOffset;
        this.replaceTextRange(startIndex, endIndex, finalInsertText, newCursorPos, newCursorPos);
    }
}
//# sourceMappingURL=editor.js.map

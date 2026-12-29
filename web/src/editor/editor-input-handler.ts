// @ts-nocheck
"use strict";
/**
 * ユーザーからのすべての入力を処理します。
 * イベントリスナーを登録し、キーボード、マウス、その他のUIイベントを解釈して、
 * CanvasEditorの対応するアクションを呼び出します。
 */
class EditorInputHandler {
    /**
     * @param {CanvasEditor} editor - 親となるCanvasEditorのインスタンス
     */
    constructor(editor) {
        this.editor = editor;
        this.canvas = editor.canvas;
        this.textarea = editor.textarea;
        this.isDragging = false;
        this.hoverTimeout = null;
        this.lastHoverIndex = -1;
        this.lastHoverClientX = 0;
        this.lastHoverClientY = 0;
    }

    getCanvasEventPoint(e) {
        const rect = this.canvas.getBoundingClientRect();
        return {
            x: e.clientX - rect.left,
            y: e.clientY - rect.top,
        };
    }
    /**
     * エディタに必要なすべてのDOMイベントリスナーを登録します。
     */
    bindEvents() {
        this.events = new AbortController();
        const on = (target, type, handler) => target.addEventListener(type, handler, { signal: this.events.signal });
        on(this.canvas, 'mousedown', this.onMouseDown.bind(this));
        on(this.canvas, 'mousemove', this.onMouseMove.bind(this));
        on(this.canvas, 'mouseleave', () => {
            clearTimeout(this.hoverTimeout);
            this.editor.domUI.hidePopup();
            this.lastHoverIndex = -1;
        });
        on(window, 'mouseup', this.onMouseUp.bind(this));
        const port = this.editor.scrollPort;
        if (port) {
            // ホイール、スクロールバー、タッチの移動量はブラウザが同じ座標で管理する。
            on(port, 'scroll', () => {
                if (this.editor.scrollX === port.scrollLeft && this.editor.scrollY === port.scrollTop) return;
                this.editor.scrollX = port.scrollLeft;
                this.editor.scrollY = port.scrollTop;
                this.dismissPointerHints();
            });
        } else {
            on(this.canvas, 'wheel', this.onWheel.bind(this));
        }
        on(document, 'click', (e) => {
            const editorContainer = this.canvas.closest('.panel');
            const problemsContainer = this.editor.domUI.problemsPanel ? this.editor.domUI.problemsPanel.parentElement : null;
            const isClickInside = (editorContainer && editorContainer.contains(e.target)) ||
                (problemsContainer && problemsContainer.contains(e.target));
            if (!isClickInside) {
                this.editor.blur();
            }
        });
        on(this.textarea, 'focus', () => {
            this.editor.setFocusState(true);
        });
        on(this.textarea, 'blur', () => {
            this.editor.setFocusState(false);
        });
        on(this.textarea, 'input', this.onInput.bind(this));
        on(this.textarea, 'keydown', this.onKeydown.bind(this));
        on(this.textarea, 'compositionstart', () => {
            this.editor.isComposing = true;
            this.editor.domUI.hideCompletion();
        });
        on(this.textarea, 'compositionupdate', (e) => {
            this.editor.compositionText = e.data;
        });
        on(this.textarea, 'compositionend', (e) => {
            this.editor.isComposing = false;
            this.editor.compositionText = '';
            this.onInput({ target: { value: e.data } });
        });
        on(this.textarea, 'copy', this.onCopy.bind(this));
        on(this.textarea, 'paste', this.onPaste.bind(this));
        on(this.textarea, 'cut', this.onCut.bind(this));
        this.resizeObserver = new ResizeObserver(() => this.editor.resizeEditor());
        this.resizeObserver.observe(this.canvas.parentElement);
    }
    dispose() {
        this.events?.abort();
        this.resizeObserver?.disconnect();
        clearTimeout(this.hoverTimeout);
        this.lastHoverIndex = -1;
    }
    onCopy(e) {
        e.preventDefault();
        if (!this.editor.hasSelection())
            return;
        const { start, end } = this.editor.getSelectionRange();
        const selectedText = this.editor.text.substring(start, end);
        e.clipboardData.setData('text/plain', selectedText);
    }
    insertText(text) {
        if (!this.editor.applyCoreStateCommand({ kind: 'insert_text', text })) {
            this.editor.insertText(text);
        }
    }
    onPaste(e) {
        e.preventDefault();
        if (!this.editor.getEditable || !this.editor.getEditable())
            return;
        const pasteText = e.clipboardData.getData('text/plain');
        if (pasteText) {
            this.insertText(this.editor.normalizeEditorText(pasteText));
        }
    }
    onCut(e) {
        e.preventDefault();
        if (!this.editor.getEditable || !this.editor.getEditable())
            return;
        if (!this.editor.hasSelection())
            return;
        this.onCopy(e);
        this.editor.deleteSelection();
    }
    cursorIndexAt(point, gutter = false) {
        const { utils, renderer, lines, lineYPositions, scrollX, scrollY, lineStartIndices } = this.editor;
        const layout = renderer?.layout;
        const rows = layout?.count === lines.length ? layout.rows : undefined;
        return utils.getCursorIndexFromCoords(point.x, point.y, lines, lineYPositions,
            scrollX, scrollY, gutter, lineStartIndices, rows);
    }
    onMouseDown(e) {
        e.preventDefault();
        this.editor.focus();
        clearTimeout(this.hoverTimeout);
        this.editor.domUI.hidePopup();
        this.lastHoverIndex = -1;
        const point = this.getCanvasEventPoint(e);
        if (point.x < this.editor.geom.gutterWidth) {
            const clickedRow = this.editor.indexToRowCol(this.cursorIndexAt(point, true)).row;
            if (this.editor.foldingRangeByStartLine.has(clickedRow)) {
                this.editor.toggleFold(clickedRow);
            }
            return;
        }
        this.isDragging = true;
        const pos = this.cursorIndexAt(point);
        this.editor.setCursor(pos);
        this.editor.selectionStart = this.editor.cursor;
        this.editor.selectionEnd = this.editor.cursor;
        this.editor.domUI.hideCompletion();
    }
    onMouseMove(e) {
        const point = this.getCanvasEventPoint(e);
        const pos = this.cursorIndexAt(point);
        this.lastHoverClientX = e.clientX;
        this.lastHoverClientY = e.clientY;
        if (this.isDragging) {
            this.editor.domUI.hidePopup();
            clearTimeout(this.hoverTimeout);
            this.lastHoverIndex = -1;
            this.editor.setCursor(pos);
            this.editor.selectionEnd = this.editor.cursor;
        }
        else {
            this.lastHoverIndex = pos;
            this.editor.domUI.hidePopup();
            clearTimeout(this.hoverTimeout);
            this.hoverTimeout = setTimeout(() => this.handleHover(pos, this.lastHoverClientX, this.lastHoverClientY), 1000);
        }
    }
    async handleHover(pos, clientX, clientY) {
        const diagnostic = this.editor.diagnostics.find(d => pos >= d.startIndex && pos < d.endIndex);
        if (diagnostic) {
            this.editor.domUI.showDiagnostic(diagnostic, clientX, clientY);
            return;
        }
        if (!this.editor.languageProvider)
            return;
        const hoverInfo = await this.editor.languageProvider.getHoverInfo(pos);
        if (hoverInfo && hoverInfo.content && this.lastHoverIndex === pos && this.lastHoverClientX === clientX && this.lastHoverClientY === clientY) {
            this.editor.domUI.showPopup(hoverInfo.content, clientX, clientY);
        }
    }
    onMouseUp() {
        this.isDragging = false;
        this.editor.preferredCursorX = -1;
        this.editor.scheduleCursorDerivedHighlights();
    }
    dismissPointerHints() {
        clearTimeout(this.hoverTimeout);
        this.lastHoverIndex = -1;
        this.editor.domUI.hidePopup();
        this.editor.domUI.hideCompletion();
    }
    // 単独で組み込まれた CanvasEditor でも本文の寸法と同じ単位を使用する。
    onWheel(e) {
        if (e.ctrlKey || e.metaKey) return;
        e.preventDefault();
        this.dismissPointerHints();
        this.editor.renderer.recalculateLinePositions();
        const { width, height } = this.canvas.getBoundingClientRect();
        const unit = e.deltaMode === 1 ? this.editor.geom.lineHeight : 1;
        const x = e.shiftKey && !e.deltaX ? e.deltaY : e.deltaX;
        const y = e.shiftKey ? 0 : e.deltaY;
        this.editor.setScrollPosition(
            this.editor.scrollX + x * (e.deltaMode === 2 ? width : unit),
            this.editor.scrollY + y * (e.deltaMode === 2 ? height : unit),
        );
    }
    onInput(e) {
        if (this.editor.isComposing)
            return;
        if (!this.editor.getEditable || !this.editor.getEditable()) {
            this.textarea.value = '';
            return;
        }
        const newText = e.target.value;
        if (newText) {
            this.insertText(newText);
            this.textarea.value = '';
            this.editor.triggerCompletion();
        }
    }
    async onKeydown(e) {
        if (this.editor.isComposing || e.isComposing)
            return;
        const isEditable = !this.editor.getEditable || this.editor.getEditable();
        const coreBridge = this.editor.getCoreBridge ? this.editor.getCoreBridge() : null;
        if (coreBridge && typeof coreBridge.mapKeyboardEventToCoreCommand === 'function') {
            const coreCommand = coreBridge.mapKeyboardEventToCoreCommand({
                key: e.key,
                ctrlKey: e.ctrlKey,
                metaKey: e.metaKey,
                shiftKey: e.shiftKey,
                altKey: e.altKey,
            });
            if (coreCommand && this.editor.applyCoreStateCommand(coreCommand)) {
                e.preventDefault();
                return;
            }
        }
        if (this.editor.domUI.isCompletionVisible) {
            switch (e.key) {
                case 'ArrowUp':
                    e.preventDefault();
                    this.editor.domUI.updateCompletionSelection(-1);
                    return;
                case 'ArrowDown':
                    e.preventDefault();
                    this.editor.domUI.updateCompletionSelection(1);
                    return;
                case 'Enter':
                case 'Tab':
                    e.preventDefault();
                    this.editor.acceptCompletion();
                    return;
                case 'Escape':
                    e.preventDefault();
                    this.editor.domUI.hideCompletion();
                    return;
            }
        }
        if ((e.ctrlKey || e.metaKey)) {
            switch (e.key.toLowerCase()) {
                case '/':
                    if (!isEditable)
                        return;
                    e.preventDefault();
                    if (this.editor.languageProvider) {
                        const { start, end } = this.editor.getSelectionRange();
                        const result = await this.editor.languageProvider.toggleComment(start, end);
                        if (result) {
                            this.editor.applyTextEdit(result.newText, result.newSelectionStart, result.newSelectionEnd);
                        }
                    }
                    return;
            }
        }
        if (e.key === 'F12') {
            e.preventDefault();
            if (this.editor.languageProvider) {
                const location = await this.editor.languageProvider.getDefinitionLocation(this.editor.cursor);
                if (location) {
                    if (location.isCrossFile || (location.targetPath && location.targetPath !== this.editor.languageProvider.path)) {
                        if (typeof this.editor.onDefinitionNavigation === 'function') {
                            this.editor.onDefinitionNavigation(location);
                        }
                        return;
                    }
                    const targetIndex = typeof location.targetRange?.startIndex === 'number'
                        ? location.targetRange.startIndex
                        : location.targetIndex;
                    this.editor.setCursor(targetIndex);
                    this.editor.selectionStart = this.editor.selectionEnd = this.editor.cursor;
                }
            }
            return;
        }
        switch (e.key) {
            case 'Enter':
                if (!isEditable)
                    return;
                e.preventDefault();
                await this.editor.handleEnterKey();
                return;
            case 'ArrowLeft':
            case 'ArrowRight':
                if (!e.ctrlKey && !e.metaKey) {
                    const direction = e.key === 'ArrowLeft' ? 'left' : 'right';
                    if (this.editor.applyCoreStateCommand({ kind: 'move_cursor', direction, extendSelection: e.shiftKey })) {
                        this.editor.domUI.hideCompletion();
                        e.preventDefault();
                        this.editor.preferredCursorX = -1;
                        return;
                    }
                }
                if (e.ctrlKey) {
                    e.preventDefault();
                    const direction = e.key === 'ArrowLeft' ? 'left' : 'right';
                    if (this.editor.languageProvider) {
                        const result = await this.editor.languageProvider.getNextWordBoundary(this.editor.cursor, direction);
                        if (result && typeof result.targetIndex === 'number') {
                            this.editor.setCursor(result.targetIndex);
                        }
                    }
                    else {
                        this.editor.handleArrowKeys(new KeyboardEvent('keydown', { key: e.key, shiftKey: e.shiftKey }));
                    }
                    if (e.shiftKey)
                        this.editor.selectionEnd = this.editor.cursor;
                    else
                        this.editor.selectionStart = this.editor.selectionEnd = this.editor.cursor;
                    this.editor.scheduleCursorDerivedHighlights();
                    return;
                }
            // Fallthrough for non-ctrl movement
            case 'ArrowUp':
            case 'ArrowDown':
                if (this.editor.applyCoreStateCommand({
                    kind: 'move_cursor_vertical',
                    direction: e.key === 'ArrowUp' ? 'up' : 'down',
                    extendSelection: e.shiftKey,
                })) {
                    this.editor.domUI.hideCompletion();
                    e.preventDefault();
                    return;
                }
                this.editor.domUI.hideCompletion();
                e.preventDefault();
                this.editor.handleArrowKeys(e);
                break;
            case 'Home':
            case 'End':
                if (e.ctrlKey || e.metaKey) {
                    e.preventDefault();
                    this.editor.setCursor(e.key === 'Home' ? 0 : this.editor.text.length);
                    if (!e.shiftKey) this.editor.selectionStart = this.editor.cursor;
                    this.editor.selectionEnd = this.editor.cursor;
                    return;
                }
                if (this.editor.applyCoreStateCommand({
                    kind: 'move_cursor_line_boundary',
                    boundary: e.key === 'Home' ? 'home' : 'end',
                    extendSelection: e.shiftKey,
                })) {
                    this.editor.domUI.hideCompletion();
                    e.preventDefault();
                    return;
                }
                this.editor.domUI.hideCompletion();
                e.preventDefault();
                this.editor.handleHomeEndKeys(e);
                break;
            case 'PageUp':
            case 'PageDown':
                if (this.editor.applyCoreStateCommand({
                    kind: 'move_cursor_page',
                    direction: e.key === 'PageUp' ? 'up' : 'down',
                    pageSize: this.editor.visibleLines || 1,
                    extendSelection: e.shiftKey,
                })) {
                    this.editor.domUI.hideCompletion();
                    e.preventDefault();
                    return;
                }
                this.editor.domUI.hideCompletion();
                e.preventDefault();
                this.editor.handlePageKeys(e);
                break;
            case 'Insert':
                return;
            case 'Backspace':
                if (!isEditable)
                    return;
                e.preventDefault();
                if (!this.editor.applyCoreStateCommand({ kind: 'delete_backward' })) {
                    if (this.editor.hasSelection()) {
                        this.editor.deleteSelection();
                    }
                    else if (this.editor.cursor > 0) {
                        const prevCursor = this.editor.cursor - 1;
                        this.editor.replaceTextRange(prevCursor, this.editor.cursor, '', prevCursor, prevCursor);
                    }
                }
                this.editor.triggerCompletion();
                break;
            case 'Delete':
                if (!isEditable)
                    return;
                e.preventDefault();
                if (!this.editor.applyCoreStateCommand({ kind: 'delete_forward' })) {
                    if (this.editor.hasSelection()) {
                        this.editor.deleteSelection();
                    }
                    else if (this.editor.cursor < this.editor.text.length) {
                        this.editor.replaceTextRange(this.editor.cursor, this.editor.cursor + 1, '', this.editor.cursor, this.editor.cursor);
                    }
                }
                this.editor.triggerCompletion();
                break;
            case 'Tab':
                e.preventDefault();
                if (!isEditable)
                    return;
                if (this.editor.languageProvider) {
                    const { start, end } = this.editor.getSelectionRange();
                    const result = await this.editor.languageProvider.adjustIndentation(start, end, e.shiftKey);
                    if (result) {
                        this.editor.applyTextEdit(result.newText, result.newSelectionStart, result.newSelectionEnd);
                    }
                }
                else {
                    this.editor.insertText('\t');
                }
                return;
            default:
                if (!isEditable && e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
                    e.preventDefault();
                    return;
                }
                this.editor.preferredCursorX = -1;
                break;
        }
    }
}
//# sourceMappingURL=editor-input-handler.js.map

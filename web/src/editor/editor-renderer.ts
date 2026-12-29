// @ts-nocheck
"use strict";
/**
 * Canvasへの描画処理をすべて担当します。
 * エディタの状態（テキスト、カーソル、選択範囲など）を受け取り、それをCanvas上にレンダリングします。
 */
class EditorRenderer {
    /**
     * @param {CanvasEditor} editor - 親となるCanvasEditorのインスタンス
     */
    constructor(editor) {
        this.editor = editor;
        this.ctx = editor.ctx;
        this.lastBlinkTime = 0;
        this.lastFrameTime = 0;
        this.targetFPS = 60;
        this.frame = null;
        this.drawFrame = this.renderLoop.bind(this);
        this.invalidate = () => { this.drawn = null; };
        this.restoreContext = () => {
            const dpr = window.devicePixelRatio || 1;
            this.ctx.setTransform(1, 0, 0, 1, 0, 0);
            this.ctx.scale(dpr, dpr);
            this.ctx.font = this.editor.font;
            this.ctx.textBaseline = 'middle';
            this.invalidate();
        };
        this.refreshFont = () => {
            this.editor.setFontSize?.(this.editor.fontSize);
            this.invalidate();
        };
    }

    /**
     * 各行のY座標を再計算します。折り畳みされた行は -1 としてマークします。
     */
    recalculateLinePositions() {
        const { padding, lineHeight } = this.editor.geom;
        const lineCount = this.editor.lines.length;
        const folds = this.editor.foldedLines;
        const ranges = this.editor.foldingRangeByStartLine || this.editor.foldingRanges;
        const layout = this.layout;
        // 各行は等高である。スクロールや色の変更では行位置を再計算しない。
        if (!layout || layout.count !== lineCount || layout.height !== lineHeight
            || layout.padding !== padding || layout.folded.length !== folds.size
            || folds.size && (layout.ranges !== ranges || !layout.folded.every(i => folds.has(i)))) {
            const rows = folds.size ? [] : null;
            const positions = new Array(lineCount).fill(-1);
            let visible = 0;
            for (let i = 0; i < lineCount; i++) {
                positions[i] = padding + visible++ * lineHeight;
                if (!rows) continue;
                rows.push(i);
                if (!folds.has(i)) continue;
                const foldRange = this.editor.foldingRangeByStartLine
                    ? ranges.get(i)
                    : ranges.find(r => r.startLine === i);
                if (foldRange && foldRange.endLine > i) i = foldRange.endLine;
            }
            this.editor.lineYPositions = positions;
            this.layout = { count: lineCount, height: lineHeight, padding, folded: [...folds], ranges, rows };
        }

        const { gutterWidth, h_width } = this.editor.geom;
        const current = this.layout;
        if (current.lines !== this.editor.lines || current.half !== h_width || current.gutter !== gutterWidth) {
            // 折り畳んだ本文はスクロール範囲に含めない。最大幅を超え得る行だけを計測する。
            let maxWidth = 0;
            const count = current.rows?.length ?? lineCount;
            for (let row = 0; row < count; row++) {
                const i = current.rows?.[row] ?? row;
                const range = folds.has(i) && ranges?.get?.(i);
                const line = this.editor.lines[i] + this.foldPlaceholder(range);
                if (line.length * 2 * h_width > maxWidth) {
                    maxWidth = Math.max(maxWidth, this.editor.utils.measureText(line));
                }
            }
            current.lines = this.editor.lines;
            current.half = h_width;
            current.gutter = gutterWidth;
            current.width = Math.ceil(gutterWidth + padding * 2 + maxWidth);
            current.totalHeight = padding * 2 + count * lineHeight;
            const extent = this.editor.scrollExtent;
            if (extent) {
                extent.style.width = current.width + 'px';
                extent.style.height = current.totalHeight + 'px';
                this.editor.setScrollPosition(this.editor.scrollX, this.editor.scrollY);
            }
        }

        const dpr = window.devicePixelRatio || 1;
        const cssHeight = this.editor.canvas.height / dpr;
        this.editor.visibleLines = Math.max(1, Math.floor(cssHeight / lineHeight));
    }

    foldPlaceholder(range) {
        return range ? ' ... (' + (range.endLine - range.startLine) + ' lines)' : '';
    }

    /**
     * レンダリングループを開始します。
     */
    start() {
        if (this.frame !== null) return;
        this.invalidate();
        window.document?.fonts?.addEventListener('loadingdone', this.refreshFont);
        this.editor.canvas.addEventListener?.('contextrestored', this.restoreContext);
        this.lastFrameTime = performance.now();
        this.frame = requestAnimationFrame(this.drawFrame);
    }

    dispose() {
        if (this.frame !== null) cancelAnimationFrame(this.frame);
        this.frame = null;
        window.document?.fonts?.removeEventListener('loadingdone', this.refreshFont);
        this.editor.canvas.removeEventListener?.('contextrestored', this.restoreContext);
        this.invalidate();
    }

    // 行と解析結果の配列は、編集や解析の完了時に置き換わる。
    // 折り畳みだけは同じ集合を更新するため、前回の表示行とも照合する。
    needsRedraw() {
        const e = this.editor;
        const view = [
            e.canvas.width, e.canvas.height, window.devicePixelRatio,
            e.font, e.geom.padding, e.geom.lineHeight, e.geom.gutterWidth, e.geom.h_width,
            e.scrollX, e.scrollY, e.lines, e.tokensByLine, e.diagnosticsByLine,
            e.foldingRangeByStartLine, e.foldedLines.size, e.highlightedOccurrences, e.bracketHighlights,
            e.cursor, e.selectionStart, e.selectionEnd, e.isFocused, e.cursorBlinkState,
            e.isOverwriteMode, e.isComposing, e.compositionText, e.colors, e.langConfig,
            e.langConfig.highlightIndent, e.langConfig.highlightWhitespace,
            e.langConfig.highlightTrailingSpaces, e.langConfig.showNewlineSymbols,
        ];
        if (this.drawn && view.every((value, i) => value === this.drawn[i])
            && (!e.foldedLines.size || this.layout?.folded.every(row => e.foldedLines.has(row)))) {
            return false;
        }
        this.drawn = view;
        return true;
    }

    renderLoop(timestamp) {
        if (this.frame === null) return;
        const deltaTime = timestamp - this.lastFrameTime;
        if (deltaTime > (1000 / this.targetFPS)) {
            this.lastFrameTime = timestamp - (deltaTime % (1000 / this.targetFPS));
            this.updateCursorBlink(timestamp);
            if (this.needsRedraw()) this.render();
        }
        if (this.frame !== null) this.frame = requestAnimationFrame(this.drawFrame);
    }

    updateCursorBlink(timestamp) {
        if (this.editor.isFocused && timestamp - this.lastBlinkTime > 500) {
            this.editor.cursorBlinkState = !this.editor.cursorBlinkState;
            this.lastBlinkTime = timestamp;
        }
    }

    /**
     * エディタの状態をCanvasに描画します。
     * 横に長い行を軽快にするため、各行の「可視範囲の列」だけを描画します。
     */
    render() {
        this.recalculateLinePositions();

        const dpr = window.devicePixelRatio || 1;
        const rect = this.editor.canvas.parentElement.getBoundingClientRect();
        const { gutterWidth, padding, lineHeight } = this.editor.geom;

        // 背景
        this.ctx.clearRect(0, 0, rect.width, rect.height);
        this.ctx.fillStyle = this.editor.colors.background;
        this.ctx.fillRect(0, 0, rect.width, rect.height);

        // ガター背景（水平スクロールの影響を受けない）
        this.ctx.fillStyle = this.editor.colors.gutterBg;
        this.ctx.fillRect(0, 0, gutterWidth, rect.height);

        // 可視範囲（X）は「行先頭からの相対X」に変換して扱う
        // 画面上のテキスト領域は [gutterWidth, rect.width) をクリップし、
        // 描画座標は translate(-scrollX, -scrollY) の「ワールド座標」にする。
        const viewLeftRel = this.editor.scrollX - padding;
        const viewRightRel = this.editor.scrollX + rect.width - gutterWidth - padding;

        // 選択範囲
        const selection = this.editor.hasSelection()
            ? this.editor.getSelectionRange()
            : null;

        // カーソル（行/列）
        const cursorPos = this.editor.indexToRowCol
            ? this.editor.indexToRowCol(this.editor.cursor)
            : this.editor.utils.getPosFromIndex(this.editor.cursor, this.editor.lines);

        // 折り畳み後の表示行番号から元の行を引く。上下端の一部が見える行も含める。
        const rows = this.layout.rows;
        const firstRow = Math.max(0, Math.floor((this.editor.scrollY - padding) / lineHeight));
        const endRow = Math.min(rows ? rows.length : this.editor.lines.length,
            Math.ceil((this.editor.scrollY + rect.height - padding) / lineHeight));

        // ========== ガター描画（水平スクロールなし、垂直のみ） ==========
        this.ctx.save();
        this.ctx.translate(0, -this.editor.scrollY);
        this.ctx.textAlign = 'right';
        this.ctx.textBaseline = 'middle';
        this.ctx.font = `${this.editor.fontSize}px ${this.editor.fontFamily}`;

        for (let row = firstRow; row < endRow; row++) {
            const i = rows ? rows[row] : row;
            const y = this.editor.lineYPositions[i];

            const textY = y + lineHeight / 2;

            const isFoldable = this.editor.foldingRangeByStartLine
                ? this.editor.foldingRangeByStartLine.has(i)
                : this.editor.foldingRanges.some(r => r.startLine === i);

            if (isFoldable) {
                this.ctx.fillStyle = this.editor.foldedLines.has(i) ? this.editor.colors.foldMarker : this.editor.colors.foldMarkerHover;
                this.ctx.fillText(this.editor.foldedLines.has(i) ? '+' : '-', gutterWidth - 3, textY);
            }

            this.ctx.fillStyle = i === cursorPos.row ? this.editor.colors.lineNumberActive : this.editor.colors.lineNumber;
            this.ctx.fillText((i + 1).toString(), gutterWidth - 13, textY);
        }
        this.ctx.restore();

        // ========== テキスト描画（水平/垂直スクロール） ==========
        this.ctx.save();

        // テキスト領域だけ描く（ガターは除外）
        this.ctx.beginPath();
        this.ctx.rect(gutterWidth, 0, rect.width - gutterWidth, rect.height);
        this.ctx.clip();

        // ワールド座標へ（ここから先はスクロールが効く）
        this.ctx.translate(-this.editor.scrollX, -this.editor.scrollY);

        const lineStartX = padding + gutterWidth;

        // 参照と対応記号は開始位置の順に並ぶ。描画位置も本文を前進するので、
        // 通り過ぎた範囲は、次の文字や表示行で調べ直す必要がない。
        const rangeCursor = ranges => {
            let i = 0;
            return index => {
                while (i < ranges.length && ranges[i].endIndex <= index) i++;
                return i < ranges.length && ranges[i].startIndex <= index;
            };
        };
        const inOccurrence = rangeCursor(this.editor.highlightedOccurrences);
        const inBracket = rangeCursor(this.editor.bracketHighlights);

        // 行ループ（可視行のみ）
        for (let row = firstRow; row < endRow; row++) {
            const i = rows ? rows[row] : row;
            const y = this.editor.lineYPositions[i];

            const textY = y + lineHeight / 2;
            const line = this.editor.lines[i];
            const lineStartIndex = this.editor.lineStartIndices[i] !== undefined
                ? this.editor.lineStartIndices[i]
                : this.editor.utils.getIndexFromPos(i, 0, this.editor.lines);

            // 折り畳み表示の疑似テキスト
            const foldRange = this.editor.foldingRangeByStartLine
                ? this.editor.foldingRangeByStartLine.get(i)
                : this.editor.foldingRanges.find(r => r.startLine === i);

            const isFolded = this.editor.foldedLines.has(i) && foldRange;
            const placeholder = this.foldPlaceholder(isFolded);

            // IME の未確定文字は表示列だけを消費する。入力中の文字に
            // 後続の字句や診断を重ねず、確定済みの文字は元の位置で照合する。
            const composition = this.editor.isComposing && cursorPos.row === i ? this.editor.compositionText : '';
            const at = cursorPos.col;
            const displayLength = line.length + composition.length;
            const lineToDraw = (composition ? line.slice(0, at) + composition + line.slice(at) : line) + placeholder;
            const sourceCol = col => col < at ? col : Math.max(at, col - composition.length);

            // カレント行ハイライト
            if (this.editor.isFocused && cursorPos.row === i) {
                const yLine = y + lineHeight - 0.5;
                this.ctx.strokeStyle = this.editor.colors.currentLine;
                this.ctx.lineWidth = 1 / dpr;
                this.ctx.beginPath();
                this.ctx.moveTo(this.editor.scrollX + gutterWidth, yLine);
                this.ctx.lineTo(this.editor.scrollX + rect.width, yLine);
                this.ctx.stroke();
            }

            // ===== 横方向の「部分描画」: 可視範囲に対応する startCol / endCol を決める =====
            // viewLeftRel / viewRightRel は行先頭（lineStartX）からの相対X
            const startCol = Math.max(0, this.editor.utils.getColFromX(lineToDraw, viewLeftRel));
            const endCol = Math.min(lineToDraw.length, this.editor.utils.getColFromX(lineToDraw, viewRightRel) + 2);

            // インデント/末尾空白判定の事前計算
            const indentEndCol = line.match(/^\s*/)[0].length;
            const lastNonSpaceIndex = (line.match(/\s*$/)?.index ?? line.length) - 1;

            // 先頭空白の色分け（startColが途中からの場合の初期化）
            let isLeading = startCol < indentEndCol;
            let spaceCountInIndent = 0;
            if (this.editor.langConfig.highlightIndent) {
                const upto = Math.min(startCol, indentEndCol);
                for (let k = 0; k < upto; k++) {
                    if (line[k] === ' ') {
                        spaceCountInIndent++;
                    }
                }
            }

            // トークン（行ごとのセグメント）を取得
            const tokenSegments = (this.editor.tokensByLine && this.editor.tokensByLine[i]) ? this.editor.tokensByLine[i] : [];
            let tokenSegIdx = 0;
            while (tokenSegIdx < tokenSegments.length && tokenSegments[tokenSegIdx].endCol <= sourceCol(startCol)) {
                tokenSegIdx++;
            }

            // 文字描画ループ（可視範囲のみ）
            let currentX = lineStartX + this.editor.utils.getXFromCol(lineToDraw, startCol);

            for (let j = startCol; j < endCol;) {
                // 折り畳みプレースホルダはまとめて描画して終了
                if (isFolded && j >= displayLength) {
                    const placeholderWidth = this.editor.utils.measureText(placeholder);
                    this.ctx.fillStyle = this.editor.colors.tokenColors.comment;
                    this.ctx.fillRect(currentX, y, placeholderWidth, lineHeight);
                    this.ctx.fillStyle = this.editor.colors.background;
                    this.ctx.fillText(placeholder, currentX, textY);
                    break;
                }

                const char = lineToDraw.codePointAt(j) > 0xffff ? lineToDraw.slice(j, j + 2) : lineToDraw[j];
                const charWidth = this.editor.utils.getCharWidth(char);
                const composing = j >= at && j < at + composition.length;
                const col = sourceCol(j);
                const charIndex = lineStartIndex + col;

                while (tokenSegIdx < tokenSegments.length && col >= tokenSegments[tokenSegIdx].endCol) {
                    tokenSegIdx++;
                }
                const token = tokenSegments[tokenSegIdx];
                const tokenType = !composing && token && col >= token.startCol ? token.type : null;
                const inSelection = !composing && selection && charIndex >= selection.start && charIndex < selection.end;
                const isOccurrence = !composing && inOccurrence(charIndex);
                const isBracket = !composing && inBracket(charIndex);
                const isTrailing = col >= lastNonSpaceIndex;

                if (inSelection) {
                    this.ctx.fillStyle = this.editor.colors.selection;
                    this.ctx.fillRect(currentX, y, charWidth, lineHeight);
                }
                else if (isOccurrence) {
                    this.ctx.fillStyle = this.editor.colors.occurrenceHighlight;
                    this.ctx.fillRect(currentX, y, charWidth, lineHeight);
                }
                else if (isBracket) {
                    this.ctx.fillStyle = this.editor.colors.bracketHighlight;
                    this.ctx.fillRect(currentX, y, charWidth, lineHeight);
                }
                else if (this.editor.langConfig.highlightTrailingSpaces && isTrailing && (char === ' ' || char === '\t')) {
                    this.ctx.fillStyle = this.editor.colors.trailingSpaceHighlight;
                    this.ctx.fillRect(currentX, y, charWidth, lineHeight);
                }
                else if (this.editor.langConfig.highlightIndent && isLeading && (char === ' ' || char === '\t' || char === '　')) {
                    if (char === ' ') {
                        this.ctx.fillStyle = Math.floor((spaceCountInIndent - 1) / 4) % 2 === 0
                            ? this.editor.colors.indentHighlight1
                            : this.editor.colors.indentHighlight2;
                        this.ctx.fillRect(currentX, y, charWidth, lineHeight);
                        spaceCountInIndent++;
                    }
                    else if (char === '\t') {
                        this.ctx.fillStyle = this.editor.colors.tabHighlight;
                        this.ctx.fillRect(currentX, y, charWidth, lineHeight);
                    }
                    else {
                        this.ctx.fillStyle = this.editor.colors.fullWidthSpaceHighlight;
                        this.ctx.fillRect(currentX, y, charWidth, lineHeight);
                    }
                }

                // 字色
                if (tokenType) {
                    this.ctx.fillStyle = this.editor.colors.tokenColors[tokenType] || this.editor.colors.tokenColors.default;
                }
                else {
                    this.ctx.fillStyle = this.editor.colors.text;
                }

                // 可視の空白記号
                if (this.editor.langConfig.highlightWhitespace && (char === ' ' || char === '\t')) {
                    this.ctx.fillStyle = this.editor.colors.whitespaceHighlight;
                    this.ctx.fillText(char === ' ' ? '·' : '→', currentX, textY);
                }
                else {
                    this.ctx.fillText(char, currentX, textY);
                }

                // 先頭空白を抜けたらリセット
                if (isLeading && char !== ' ' && char !== '\t' && char !== '　') {
                    isLeading = false;
                }

                currentX += charWidth;
                j += char.length;
            }

            // 改行記号（可視範囲内なら描画）
            if (this.editor.langConfig.showNewlineSymbols && !isFolded) {
                const newlineX = lineStartX + this.editor.utils.getXFromCol(lineToDraw, displayLength);
                if (newlineX >= this.editor.scrollX + gutterWidth && newlineX <= this.editor.scrollX + rect.width) {
                    const newlineIndex = lineStartIndex + line.length;
                    const inSelection = selection && newlineIndex >= selection.start && newlineIndex < selection.end;

                    if (inSelection) {
                        this.ctx.fillStyle = this.editor.colors.selection;
                        this.ctx.fillRect(newlineX, y, this.editor.utils.getCharWidth(' '), lineHeight);
                    }
                    this.ctx.fillStyle = this.editor.colors.whitespaceHighlight;
                    this.ctx.fillText('↵', newlineX, textY);
                }
            }

            // 診断（行ごとのセグメント）: 下線だけを描く
            const diagSegments = (this.editor.diagnosticsByLine && this.editor.diagnosticsByLine[i]) ? this.editor.diagnosticsByLine[i] : [];
            if (diagSegments.length > 0) {
                for (const diag of diagSegments) {
                    const s = Math.max(diag.startCol + (diag.startCol >= at ? composition.length : 0), startCol);
                    const e = Math.min(diag.endCol + (diag.endCol > at ? composition.length : 0), endCol);
                    if (s >= e) {
                        continue;
                    }

                    const diagX = lineStartX + this.editor.utils.getXFromCol(lineToDraw, s);
                    const diagW = this.editor.utils.measureTextRange(lineToDraw, s, e);

                    this.ctx.strokeStyle = diag.severity === 'error'
                        ? this.editor.colors.diagnosticError
                        : this.editor.colors.diagnosticWarning;

                    this.ctx.lineWidth = 2 / dpr;
                    this.ctx.beginPath();
                    this.ctx.moveTo(diagX, y + lineHeight - 2);
                    this.ctx.lineTo(diagX + diagW, y + lineHeight - 2);
                    this.ctx.stroke();
                }
            }
        }

        // ========== カーソル描画 ==========
        if (this.editor.cursorBlinkState && this.editor.isFocused) {
            const lineY = this.editor.lineYPositions[cursorPos.row];
            if (lineY !== -1) {
                const cursorX = (padding + gutterWidth) + this.editor.utils.getXFromCol(this.editor.lines[cursorPos.row], cursorPos.col);
                this.ctx.fillStyle = this.editor.colors.cursor;
                this.ctx.fillRect(cursorX, lineY, this.editor.isOverwriteMode ? this.editor.utils.getCharWidth(' ') : 1 / dpr, lineHeight);
            }
        }

        this.ctx.restore();

        // hidden textarea 等の位置更新
        this.editor.updateTextareaPosition();
    }
}
//# sourceMappingURL=editor-renderer.js.map

// カーソル位置は UTF-16 のオフセットで保持し、移動と削除は書記素クラスタを単位とする。
const graphemes = new Intl.Segmenter(undefined, { granularity: 'grapheme' });

export class InputLine {
    text = '';
    cursor = 0;
    private saved = '';
    private historyIndex: number | undefined;

    get prefix() {
        return this.text.slice(0, this.cursor);
    }

    insert(data: string) {
        this.text = this.prefix + data + this.text.slice(this.cursor);
        this.cursor += data.length;
        this.snapToBoundary();
    }

    left() {
        const previous = graphemes.segment(this.text).containing(this.cursor - 1);
        if (previous) this.cursor = previous.index;
    }

    right() {
        const current = graphemes.segment(this.text).containing(this.cursor);
        if (current) this.cursor = current.index + current.segment.length;
    }

    backspace() {
        const tail = this.text.slice(this.cursor);
        this.left();
        this.text = this.prefix + tail;
        this.snapToBoundary();
    }

    delete() {
        const at = this.cursor;
        const first = this.prefix;
        this.right();
        this.text = first + this.text.slice(this.cursor);
        this.cursor = at;
        this.snapToBoundary();
    }

    home() {
        this.cursor = 0;
    }

    end() {
        this.cursor = this.text.length;
    }

    eraseToEnd() {
        this.text = this.prefix;
    }

    eraseToStart() {
        this.text = this.text.slice(this.cursor);
        this.home();
    }

    recall(history: readonly string[], change: -1 | 1) {
        if (this.historyIndex === undefined) {
            if (change > 0 || history.length === 0) return;
            this.saved = this.text;
        }
        const next = Math.max(0, (this.historyIndex ?? history.length) + change);
        this.historyIndex = next < history.length ? next : undefined;
        this.text = history[next] ?? this.saved;
        this.end();
    }

    take(): string {
        const input = this.text;
        this.text = '';
        this.cursor = 0;
        this.historyIndex = undefined;
        this.saved = '';
        return input;
    }

    private snapToBoundary() {
        if (this.cursor === 0 || this.cursor === this.text.length) return;
        const next = graphemes.segment(this.text).containing(this.cursor);
        if (next && next.index < this.cursor) this.cursor = next.index + next.segment.length;
    }
}

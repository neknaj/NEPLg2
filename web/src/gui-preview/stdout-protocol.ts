import {
    GuiPreviewCommandFrame,
    GuiPreviewDrawCommand,
    GuiPreviewInputTarget,
    GuiPreviewTextAlign,
    guiPreviewRgba,
} from './commands.js';

export const GUI_STDOUT_FRAME_BEGIN = 'NEPLG2_GUI_FRAME_BEGIN';
export const GUI_STDOUT_FILL_RECT = 'NEPLG2_GUI_FILL_RECT';
export const GUI_STDOUT_RGBA_ROW = 'NEPLG2_GUI_RGBA_ROW';
export const GUI_STDOUT_TEXT_RUN = 'NEPLG2_GUI_TEXT_RUN';
export const GUI_STDOUT_VERTICAL_TEXT_RUN = 'NEPLG2_GUI_VERTICAL_TEXT_RUN';
export const GUI_STDOUT_TEXT_LINES = 'NEPLG2_GUI_TEXT_LINES';
export const GUI_STDOUT_VERTICAL_TEXT_LINES = 'NEPLG2_GUI_VERTICAL_TEXT_LINES';
export const GUI_STDOUT_ACTION_RECT = 'NEPLG2_GUI_ACTION_RECT';
export const GUI_STDOUT_SESSION_STATE = 'NEPLG2_GUI_SESSION_STATE';
export const GUI_STDOUT_ANIMATE_MS = 'NEPLG2_GUI_ANIMATE_MS';
export const GUI_STDOUT_FRAME_END = 'NEPLG2_GUI_FRAME_END';

export type GuiWebStdoutProtocolErrorKind =
    | 'invalid-frame-begin'
    | 'invalid-frame-state'
    | 'invalid-fill-rect'
    | 'invalid-rgba-row'
    | 'invalid-text-run'
    | 'invalid-action-rect'
    | 'invalid-session-state'
    | 'invalid-animation-timer'
    | 'invalid-color'
    | 'unsupported-protocol-line';

export type GuiWebStdoutProtocolError = {
    kind: GuiWebStdoutProtocolErrorKind;
    path: string;
    expected: string;
    actual: string;
};

export type GuiWebStdoutProtocolEvent =
    | { kind: 'text'; text: string }
    | { kind: 'frame'; frame: GuiPreviewCommandFrame & { windowId: number } }
    | { kind: 'session-state'; state: string }
    | { kind: 'animation-timer'; windowId: number; timerId: number; intervalMs: number }
    | { kind: 'error'; error: GuiWebStdoutProtocolError };

type TextHeader = Omit<Extract<GuiPreviewDrawCommand, { kind: 'text-run' }>, 'text'>;

type GuiWebStdoutProtocolState =
    | { kind: 'idle' }
    | {
        kind: 'building-frame';
        windowId: number;
        title: string;
        width: number;
        height: number;
        commands: GuiPreviewDrawCommand[];
        inputTargets: GuiPreviewInputTarget[];
        pendingText:
            | { kind: 'none' }
            | { kind: 'lines'; header: TextHeader; count: number; lines: string[] };
    };

type ProtocolResult<Value> =
    | { kind: 'ok'; value: Value }
    | { kind: 'err'; error: GuiWebStdoutProtocolError };

export class GuiWebStdoutProtocolParser {
    private pendingLine: string;
    private forwarding = false;
    private state: GuiWebStdoutProtocolState;

    constructor() {
        this.pendingLine = '';
        this.state = { kind: 'idle' };
    }

    reset() {
        this.pendingLine = '';
        this.forwarding = false;
        this.state = { kind: 'idle' };
    }

    pushText(text: string): GuiWebStdoutProtocolEvent[] {
        const events: GuiWebStdoutProtocolEvent[] = [];
        for (let offset = 0; offset < text.length;) {
            const lf = text.indexOf('\n', offset);
            const end = lf < 0 ? text.length : lf;
            const part = this.pendingLine + text.slice(offset, end);
            this.pendingLine = '';
            const start = part.trimStart();
            // 行頭が GUI 命令の候補である間だけ判定を保留する。端末の CR と改行はそのまま渡す。
            const candidate = !this.forwarding && (
                this.state.kind === 'building-frame' || isProtocolLine(start)
                || (lf < 0 && GUI_PREFIX.startsWith(start))
            );
            if (!candidate) {
                events.push({ kind: 'text', text: lf < 0 ? part : part + '\n' });
                this.forwarding = lf < 0;
            } else if (lf < 0) {
                this.pendingLine = part;
            } else {
                events.push(...this.handleLine(part));
            }
            offset = end + 1;
        }
        return events;
    }

    // 入力待ちの直前には、改行のないプロンプトも端末へ送る。
    beforeInput(): GuiWebStdoutProtocolEvent[] {
        if (!this.pendingLine || this.state.kind !== 'idle' || isProtocolLine(this.pendingLine.trimStart())) return [];
        const text = this.pendingLine;
        this.pendingLine = '';
        this.forwarding = true;
        return [{ kind: 'text', text }];
    }

    flush(): GuiWebStdoutProtocolEvent[] {
        const events: GuiWebStdoutProtocolEvent[] = [];
        this.forwarding = false;
        if (this.pendingLine.length > 0) {
            if (this.state.kind === 'idle' || this.state.pendingText.kind === 'none') {
                events.push(...this.handleLine(this.pendingLine));
            }
            this.pendingLine = '';
        }
        if (this.state.kind === 'building-frame') {
            const body = this.state.pendingText;
            events.push({
                kind: 'error',
                error: body.kind === 'lines'
                    ? err('invalid-text-run', '$.text', body.count + ' complete lines', body.lines.length + ' before end of stdout')
                    : err('invalid-frame-state', '$', GUI_STDOUT_FRAME_END, 'end of stdout'),
            });
            this.state = { kind: 'idle' };
        }
        return events;
    }

    private handleLine(rawLine: string): GuiWebStdoutProtocolEvent[] {
        // 宣言された行数までは命令名も空白も CR も本文の一部として扱う。
        if (this.state.kind === 'building-frame' && this.state.pendingText.kind === 'lines') {
            const body = this.state.pendingText;
            body.lines.push(rawLine);
            if (body.lines.length === body.count) {
                this.state.commands.push({ ...body.header, text: body.lines.join('\n') });
                this.state.pendingText = { kind: 'none' };
            }
            return [];
        }
        const line = rawLine.trim();
        if (!isProtocolLine(line)) {
            if (this.state.kind === 'building-frame') {
                return this.abortFrameWithError(
                    err('unsupported-protocol-line', '$.line', 'GUI protocol command', rawLine),
                );
            }
            return [{ kind: 'text', text: rawLine }];
        }

        if (line.startsWith(GUI_STDOUT_FRAME_BEGIN)) {
            return this.handleFrameBegin(line);
        }
        if (line === GUI_STDOUT_FRAME_END) {
            return this.handleFrameEnd();
        }
        if (line.startsWith(GUI_STDOUT_FILL_RECT)) {
            return this.handleFillRect(line);
        }
        if (line.startsWith(GUI_STDOUT_RGBA_ROW)) {
            return this.handleRgbaRow(line);
        }
        if (line.startsWith(GUI_STDOUT_TEXT_RUN) || line.startsWith(GUI_STDOUT_VERTICAL_TEXT_RUN)
            || line.startsWith(GUI_STDOUT_TEXT_LINES) || line.startsWith(GUI_STDOUT_VERTICAL_TEXT_LINES)) {
            return this.handleTextRun(rawLine.trimStart().replace(/\r$/, ''));
        }
        if (line.startsWith(GUI_STDOUT_ACTION_RECT)) {
            return this.handleActionRect(line);
        }
        if (line.startsWith(GUI_STDOUT_SESSION_STATE)) {
            return this.handleSessionState(line);
        }
        if (line.startsWith(GUI_STDOUT_ANIMATE_MS)) {
            return this.handleAnimationTimer(line);
        }
        return [{
            kind: 'error',
            error: err('unsupported-protocol-line', '$.line', 'known GUI protocol command', line),
        }];
    }

    private handleFrameBegin(line: string): GuiWebStdoutProtocolEvent[] {
        if (this.state.kind === 'building-frame') {
            return this.abortFrameWithError(
                err('invalid-frame-state', '$', GUI_STDOUT_FRAME_END, GUI_STDOUT_FRAME_BEGIN),
            );
        }

        const tokens = splitFields(line);
        const windowId = readInteger(tokens, 1, '$.windowId', 'invalid-frame-begin');
        if (windowId.kind === 'err') {
            return [{ kind: 'error', error: windowId.error }];
        }
        const width = readPositiveInteger(tokens, 2, '$.width', 'invalid-frame-begin');
        if (width.kind === 'err') {
            return [{ kind: 'error', error: width.error }];
        }
        const height = readPositiveInteger(tokens, 3, '$.height', 'invalid-frame-begin');
        if (height.kind === 'err') {
            return [{ kind: 'error', error: height.error }];
        }
        const title = readRest(tokens, 4, '$.title', 'invalid-frame-begin');
        if (title.kind === 'err') {
            return [{ kind: 'error', error: title.error }];
        }

        this.state = {
            kind: 'building-frame',
            windowId: windowId.value,
            title: title.value,
            width: width.value,
            height: height.value,
            commands: [],
            inputTargets: [],
            pendingText: { kind: 'none' },
        };
        return [];
    }

    private handleFrameEnd(): GuiWebStdoutProtocolEvent[] {
        if (this.state.kind === 'idle') {
            return [{
                kind: 'error',
                error: err('invalid-frame-state', '$', GUI_STDOUT_FRAME_BEGIN, GUI_STDOUT_FRAME_END),
            }];
        }
        const frame = this.state;
        this.state = { kind: 'idle' };
        return [{
            kind: 'frame',
            frame: {
                windowId: frame.windowId,
                title: frame.title,
                width: frame.width,
                height: frame.height,
                commands: frame.commands,
                inputTargets: frame.inputTargets,
            },
        }];
    }

    private handleFillRect(line: string): GuiWebStdoutProtocolEvent[] {
        if (this.state.kind === 'idle') {
            return [{
                kind: 'error',
                error: err('invalid-frame-state', '$', GUI_STDOUT_FRAME_BEGIN, GUI_STDOUT_FILL_RECT),
            }];
        }
        const tokens = splitFields(line);
        const parsed = parseFillRect(tokens);
        if (parsed.kind === 'err') {
            return this.abortFrameWithError(parsed.error);
        }
        this.state.commands.push(parsed.value);
        return [];
    }

    private handleRgbaRow(line: string): GuiWebStdoutProtocolEvent[] {
        if (this.state.kind === 'idle') {
            return [{
                kind: 'error',
                error: err('invalid-frame-state', '$', GUI_STDOUT_FRAME_BEGIN, GUI_STDOUT_RGBA_ROW),
            }];
        }
        const tokens = splitFields(line);
        const parsed = parseRgbaRow(tokens);
        if (parsed.kind === 'err') {
            return this.abortFrameWithError(parsed.error);
        }
        this.state.commands.push(parsed.value);
        return [];
    }

    private handleActionRect(line: string): GuiWebStdoutProtocolEvent[] {
        if (this.state.kind === 'idle') {
            return [{
                kind: 'error',
                error: err('invalid-frame-state', '$', GUI_STDOUT_FRAME_BEGIN, GUI_STDOUT_ACTION_RECT),
            }];
        }
        const tokens = splitFields(line);
        const parsed = parseActionRect(tokens);
        if (parsed.kind === 'err') {
            return this.abortFrameWithError(parsed.error);
        }
        this.state.inputTargets.push(parsed.value);
        return [];
    }

    private handleTextRun(line: string): GuiWebStdoutProtocolEvent[] {
        // 先頭の 9 項目と区切り 1 文字を除き、本文の空白はそのまま渡す。
        const header = line.match(/^\S+(?:\s+\S+){8}\s/);
        const tokens = splitFields(header ? header[0] : line);
        if (this.state.kind === 'idle') {
            return [{
                kind: 'error',
                error: err('invalid-frame-state', '$', GUI_STDOUT_FRAME_BEGIN, tokens[0]),
            }];
        }
        const parsed = parseTextHeader(tokens);
        if (parsed.kind === 'err') {
            return this.abortFrameWithError(parsed.error);
        }
        const block = tokens[0] === GUI_STDOUT_TEXT_LINES || tokens[0] === GUI_STDOUT_VERTICAL_TEXT_LINES;
        if (!header) {
            const path = block ? '$.lineCount' : '$.text';
            return this.abortFrameWithError(err('invalid-text-run', path, block ? 'line count' : 'text field', 'missing'));
        }
        const field = line.slice(header[0].length);
        if (block) {
            const raw = field.trim();
            const count = Number(raw);
            if (!/^[0-9]+$/.test(raw) || count < 1 || count > 2147483647) {
                return this.abortFrameWithError(err('invalid-text-run', '$.lineCount', 'positive i32', raw));
            }
            this.state.pendingText = { kind: 'lines', header: parsed.value, count, lines: [] };
        } else {
            this.state.commands.push({ ...parsed.value, text: field });
        }
        return [];
    }

    private handleSessionState(line: string): GuiWebStdoutProtocolEvent[] {
        if (this.state.kind === 'building-frame') {
            return this.abortFrameWithError(
                err('invalid-frame-state', '$', GUI_STDOUT_FRAME_END, GUI_STDOUT_SESSION_STATE),
            );
        }
        const tokens = splitFields(line);
        const state = readRest(tokens, 1, '$.state', 'invalid-session-state');
        if (state.kind === 'err') {
            return [{ kind: 'error', error: state.error }];
        }
        return [{ kind: 'session-state', state: state.value }];
    }

    private handleAnimationTimer(line: string): GuiWebStdoutProtocolEvent[] {
        if (this.state.kind === 'building-frame') {
            return this.abortFrameWithError(
                err('invalid-frame-state', '$', GUI_STDOUT_FRAME_END, GUI_STDOUT_ANIMATE_MS),
            );
        }
        const tokens = splitFields(line);
        const windowId = readPositiveInteger(tokens, 1, '$.windowId', 'invalid-animation-timer');
        if (windowId.kind === 'err') {
            return [{ kind: 'error', error: windowId.error }];
        }
        const timerId = readPositiveInteger(tokens, 2, '$.timerId', 'invalid-animation-timer');
        if (timerId.kind === 'err') {
            return [{ kind: 'error', error: timerId.error }];
        }
        const intervalMs = readNonNegativeInteger(tokens, 3, '$.intervalMs', 'invalid-animation-timer');
        if (intervalMs.kind === 'err') {
            return [{ kind: 'error', error: intervalMs.error }];
        }
        return [{
            kind: 'animation-timer',
            windowId: windowId.value,
            timerId: timerId.value,
            intervalMs: intervalMs.value,
        }];
    }

    private abortFrameWithError(error: GuiWebStdoutProtocolError): GuiWebStdoutProtocolEvent[] {
        this.state = { kind: 'idle' };
        return [{ kind: 'error', error }];
    }
}

function parseActionRect(tokens: string[]): ProtocolResult<GuiPreviewInputTarget> {
    const x = readInteger(tokens, 1, '$.rect.x', 'invalid-action-rect');
    if (x.kind === 'err') return x;
    const y = readInteger(tokens, 2, '$.rect.y', 'invalid-action-rect');
    if (y.kind === 'err') return y;
    const width = readNonNegativeInteger(tokens, 3, '$.rect.width', 'invalid-action-rect');
    if (width.kind === 'err') return width;
    const height = readNonNegativeInteger(tokens, 4, '$.rect.height', 'invalid-action-rect');
    if (height.kind === 'err') return height;
    const actionId = readPositiveInteger(tokens, 5, '$.actionId', 'invalid-action-rect');
    if (actionId.kind === 'err') return actionId;
    return {
        kind: 'ok',
        value: {
            kind: 'action-rect',
            rect: {
                x: x.value,
                y: y.value,
                width: width.value,
                height: height.value,
            },
            actionId: actionId.value,
        },
    };
}

function parseFillRect(tokens: string[]): ProtocolResult<GuiPreviewDrawCommand> {
    const x = readInteger(tokens, 1, '$.rect.x', 'invalid-fill-rect');
    if (x.kind === 'err') return x;
    const y = readInteger(tokens, 2, '$.rect.y', 'invalid-fill-rect');
    if (y.kind === 'err') return y;
    const width = readNonNegativeInteger(tokens, 3, '$.rect.width', 'invalid-fill-rect');
    if (width.kind === 'err') return width;
    const height = readNonNegativeInteger(tokens, 4, '$.rect.height', 'invalid-fill-rect');
    if (height.kind === 'err') return height;
    const color = readColor(tokens, 5);
    if (color.kind === 'err') return color;
    return {
        kind: 'ok',
        value: {
            kind: 'fill-rect',
            rect: {
                x: x.value,
                y: y.value,
                width: width.value,
                height: height.value,
            },
            color: color.value,
        },
    };
}

function parseRgbaRow(tokens: string[]): ProtocolResult<GuiPreviewDrawCommand> {
    const x = readInteger(tokens, 1, '$.origin.x', 'invalid-rgba-row');
    if (x.kind === 'err') return x;
    const y = readInteger(tokens, 2, '$.origin.y', 'invalid-rgba-row');
    if (y.kind === 'err') return y;
    const sampleWidth = readPositiveInteger(tokens, 3, '$.sampleWidth', 'invalid-rgba-row');
    if (sampleWidth.kind === 'err') return sampleWidth;
    const cellWidth = readPositiveInteger(tokens, 4, '$.cellWidth', 'invalid-rgba-row');
    if (cellWidth.kind === 'err') return cellWidth;
    const cellHeight = readPositiveInteger(tokens, 5, '$.cellHeight', 'invalid-rgba-row');
    if (cellHeight.kind === 'err') return cellHeight;

    const expectedTokenCount = 6 + sampleWidth.value * 4;
    if (tokens.length !== expectedTokenCount) {
        return {
            kind: 'err',
            error: err('invalid-rgba-row', '$.pixels', `${sampleWidth.value} rgba8888 pixels`, `${Math.max(0, tokens.length - 6) / 4} pixels`),
        };
    }

    const pixels = [];
    for (let index = 0; index < sampleWidth.value; index += 1) {
        const color = readColor(tokens, 6 + index * 4);
        if (color.kind === 'err') return color;
        pixels.push(color.value);
    }

    return {
        kind: 'ok',
        value: {
            kind: 'rgba-row',
            origin: {
                x: x.value,
                y: y.value,
            },
            sampleWidth: sampleWidth.value,
            cellWidth: cellWidth.value,
            cellHeight: cellHeight.value,
            pixels,
        },
    };
}

function parseTextHeader(tokens: string[]): ProtocolResult<TextHeader> {
    const vertical = tokens[0] === GUI_STDOUT_VERTICAL_TEXT_RUN || tokens[0] === GUI_STDOUT_VERTICAL_TEXT_LINES;
    if (!vertical && tokens[0] !== GUI_STDOUT_TEXT_RUN && tokens[0] !== GUI_STDOUT_TEXT_LINES) {
        return {
            kind: 'err',
            error: err('invalid-text-run', '$.command', 'text run or text lines command', tokens[0]),
        };
    }
    const x = readInteger(tokens, 1, '$.origin.x', 'invalid-text-run');
    if (x.kind === 'err') return x;
    const y = readInteger(tokens, 2, '$.origin.y', 'invalid-text-run');
    if (y.kind === 'err') return y;
    const size = readPositiveInteger(tokens, 3, '$.size', 'invalid-text-run');
    if (size.kind === 'err') return size;
    const align = readTextAlign(tokens, 4);
    if (align.kind === 'err') return align;
    const color = readColor(tokens, 5);
    if (color.kind === 'err') return color;
    return {
        kind: 'ok',
        value: {
            kind: 'text-run',
            origin: {
                x: x.value,
                y: y.value,
            },
            color: color.value,
            size: size.value,
            align: align.value,
            writingMode: vertical ? 'vertical-rl' : 'horizontal-tb',
        },
    };
}

function readColor(tokens: string[], startIndex: number): ProtocolResult<ReturnType<typeof guiPreviewRgba>> {
    const red = readByte(tokens, startIndex, '$.color.red');
    if (red.kind === 'err') return red;
    const green = readByte(tokens, startIndex + 1, '$.color.green');
    if (green.kind === 'err') return green;
    const blue = readByte(tokens, startIndex + 2, '$.color.blue');
    if (blue.kind === 'err') return blue;
    const alpha = readByte(tokens, startIndex + 3, '$.color.alpha');
    if (alpha.kind === 'err') return alpha;
    return {
        kind: 'ok',
        value: guiPreviewRgba(red.value, green.value, blue.value, alpha.value),
    };
}

function readTextAlign(tokens: string[], index: number): ProtocolResult<GuiPreviewTextAlign> {
    const value = readToken(tokens, index, '$.align', 'invalid-text-run');
    if (value.kind === 'err') {
        return value;
    }
    if (value.value === 'left' || value.value === 'center' || value.value === 'right') {
        return { kind: 'ok', value: value.value };
    }
    return {
        kind: 'err',
        error: err('invalid-text-run', '$.align', 'left, center, or right', value.value),
    };
}

function readByte(tokens: string[], index: number, path: string): ProtocolResult<number> {
    const value = readInteger(tokens, index, path, 'invalid-color');
    if (value.kind === 'err') {
        return value;
    }
    if (value.value >= 0 && value.value <= 255) {
        return value;
    }
    return {
        kind: 'err',
        error: err('invalid-color', path, 'integer byte 0..255', String(value.value)),
    };
}

function readPositiveInteger(
    tokens: string[],
    index: number,
    path: string,
    kind: GuiWebStdoutProtocolErrorKind,
): ProtocolResult<number> {
    const value = readInteger(tokens, index, path, kind);
    if (value.kind === 'err') {
        return value;
    }
    if (value.value > 0) {
        return value;
    }
    return {
        kind: 'err',
        error: err(kind, path, 'integer greater than 0', String(value.value)),
    };
}

function readNonNegativeInteger(
    tokens: string[],
    index: number,
    path: string,
    kind: GuiWebStdoutProtocolErrorKind,
): ProtocolResult<number> {
    const value = readInteger(tokens, index, path, kind);
    if (value.kind === 'err') {
        return value;
    }
    if (value.value >= 0) {
        return value;
    }
    return {
        kind: 'err',
        error: err(kind, path, 'integer greater than or equal to 0', String(value.value)),
    };
}

function readInteger(
    tokens: string[],
    index: number,
    path: string,
    kind: GuiWebStdoutProtocolErrorKind,
): ProtocolResult<number> {
    const token = readToken(tokens, index, path, kind);
    if (token.kind === 'err') {
        return token;
    }
    const value = Number(token.value);
    if (Number.isInteger(value)) {
        return { kind: 'ok', value };
    }
    return {
        kind: 'err',
        error: err(kind, path, 'integer', token.value),
    };
}

function readToken(
    tokens: string[],
    index: number,
    path: string,
    kind: GuiWebStdoutProtocolErrorKind,
): ProtocolResult<string> {
    if (index < tokens.length) {
        return { kind: 'ok', value: tokens[index] };
    }
    return {
        kind: 'err',
        error: err(kind, path, 'field', 'missing'),
    };
}

function readRest(
    tokens: string[],
    index: number,
    path: string,
    kind: GuiWebStdoutProtocolErrorKind,
): ProtocolResult<string> {
    if (index < tokens.length) {
        return { kind: 'ok', value: tokens.slice(index).join(' ') };
    }
    return {
        kind: 'err',
        error: err(kind, path, 'text field', 'missing'),
    };
}

function splitFields(line: string): string[] {
    return line.trim().split(/\s+/);
}

const GUI_PREFIX = 'NEPLG2_GUI_';

function isProtocolLine(line: string): boolean {
    return line.startsWith(GUI_PREFIX);
}

function err(
    kind: GuiWebStdoutProtocolErrorKind,
    path: string,
    expected: string,
    actual: string,
): GuiWebStdoutProtocolError {
    return {
        kind,
        path,
        expected,
        actual,
    };
}

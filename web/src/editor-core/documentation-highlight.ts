import type { EditorToken, EditorTokenType } from './language-analysis.js';
import { scanLine } from './nepl-highlight.js';

export const DOCUMENTATION_TYPES = [
    'doc-marker', 'doc-key', 'doc-option', 'doc-string', 'doc-ruby', 'doc-code',
    'doc-list', 'doc-heading', 'doc-link', 'doc-keyword', 'doc-type', 'doc-number', 'doc-function',
] as const;

type DocType = typeof DOCUMENTATION_TYPES[number] | 'comment';
type Emit = (start: number, end: number, type: DocType) => void;

function docMarker(text: string, start: number): boolean {
    return text.startsWith('//:', start) || text.startsWith('///', start) && text[start + 3] !== '/';
}

function commentOrBlankLine(text: string, start: number): boolean {
    while (text[start] === ' ' || text[start] === '\t') start++;
    return start === text.length || text[start] === '\r' || text[start] === '\n' || text.startsWith('//', start);
}

// 文書の収集時には、途中の空行と通常コメントを読み飛ばす。
// 編集箇所が通常の行に変わった場合も、後続の文書行を新しい区切りから読み直す。
export function documentationEditRange(text: string, previous: string, start: number, end: number, delta: number) {
    if (commentOrBlankLine(text, start)) {
        while (start > 0) {
            const above = start === 1 ? 0 : text.lastIndexOf('\n', start - 2) + 1;
            if (!commentOrBlankLine(text, above)) break;
            start = above;
        }
    }
    const lastLine = (s: string, limit: number) => limit === 0 ? 0 : s.lastIndexOf('\n', limit - 1) + 1;
    if (commentOrBlankLine(text, lastLine(text, end)) || commentOrBlankLine(previous, lastLine(previous, end - delta))) {
        while (end < text.length && commentOrBlankLine(text, end + 1)) {
            const next = text.indexOf('\n', end + 1);
            end = next < 0 ? text.length : next;
        }
    }
    return { start, end };
}

// ルビや対訳をリンクのラベルにも使える。入れ子の各段で斜線と終端の位置を対応させ、
// 対応が未確定の記号は本文に残す。コードと数式の内部は文書の記法として解釈しない。
function inline(text: string, start: number, emit: Emit, base: DocType): void {
    type Part = { start: number; end: number; type?: DocType; enter?: DocType; leave?: boolean };
    const parts: Part[] = [];
    const labels: { open: Part; slash?: Part }[] = [];
    let links: Map<number, number> | undefined;
    const part = (start: number, end: number, type?: DocType) => {
        const item: Part = { start, end, type };
        parts.push(item);
        return item;
    };
    const pattern = /\\.|`[^`]*`|\$\$[^$]*\$\$|\$[^$]*\$|\*\*[^*]+\*\*|~~[^~]+~~|\*[^*]+\*|[\[\]{}\/]/gu;
    pattern.lastIndex = start;
    for (let match; (match = pattern.exec(text));) {
        const value = match[0];
        if (value[0] === '\\') continue;
        const a = match.index;
        const b = pattern.lastIndex;
        if (value === '[' || value === '{') {
            labels.push({ open: part(a, b) });
        } else if (value === '/') {
            const label = labels.at(-1);
            if (label && !label.slash) label.slash = part(a, b);
        } else if (value === ']' || value === '}') {
            const label = labels.at(-1);
            if (!label || text[label.open.start] !== (value === ']' ? '[' : '{')) continue;
            labels.pop();
            const { open, slash } = label;
            const target = value === ']' && text[b] === '(' ? (links ??= linkTargets(text)).get(b) : undefined;
            if (target !== undefined) {
                open.type = 'doc-marker';
                open.enter = 'doc-link';
                part(a, b + 1, 'doc-marker').leave = true;
                part(b + 1, target, 'doc-link');
                part(target, target + 1, 'doc-marker');
                pattern.lastIndex = target + 1;
            } else if (slash) {
                open.type = slash.type = 'doc-marker';
                if (text[b] === ':') open.enter = 'doc-key';
                slash.leave = !!open.enter;
                slash.enter = 'doc-ruby';
                part(a, b, 'doc-marker').leave = true;
                if (text[b] === ':') part(b, b + 1, 'doc-marker');
            }
        } else {
            const n = value.length > 2 && value[0] === value[1] ? 2 : 1;
            part(a, a + n, 'doc-marker');
            part(a + n, b - n, value[0] === '*' || value[0] === '~' ? 'doc-heading' : 'doc-code');
            part(b - n, b, 'doc-marker');
        }
    }
    let at = start;
    const context = [base];
    for (const item of parts) {
        if (!item.type) continue;
        emit(at, item.start, context[context.length - 1]);
        emit(item.start, item.end, item.type);
        if (item.leave) context.pop();
        if (item.enter) context.push(item.enter);
        at = item.end;
    }
    emit(at, text.length, context[context.length - 1]);
}

// 入力途中のリンクが複数あっても、その都度行末まで閉じ位置を探さない。
function linkTargets(text: string): Map<number, number> {
    const targets = new Map<number, number>();
    const stack: number[] = [];
    for (let i = 0; i < text.length; i++) {
        if (text[i] === '\\') i++;
        else if (text[i] === '(') stack.push(i);
        else if (text[i] === ')') {
            const open = stack.pop();
            if (open !== undefined) targets.set(open, i);
        }
    }
    return targets;
}

function metadata(text: string, start: number, emit: Emit): void {
    const fields = /"(?:\\.|[^"\\])*"?|'(?:\\.|[^'\\])*'?|[\[\]{},:]|[^\s\[\]{},:"']+/g;
    fields.lastIndex = start;
    for (let match; (match = fields.exec(text));) {
        const word = match[0];
        const type = /^[\[\]{},:]$/.test(word) ? 'doc-marker'
            : /^["']/.test(word) ? 'doc-string'
            : /^-?\d+(?:\.\d*)?$/.test(word) ? 'doc-number'
            : word === 'mlstr' ? 'doc-key' : 'doc-option';
        emit(match.index, fields.lastIndex, type);
    }
}

function documentationLine(line: string, emit: Emit): void {
    if (line.startsWith('##:')) {
        emit(0, 3, 'doc-marker');
        emit(3, line.length, 'doc-string');
        return;
    }
    const directive = /^neplg2:(test|example)\b/.exec(line);
    if (directive) {
        const start = directive[0].length;
        emit(0, start, 'doc-key');
        if (directive[1] === 'example') emit(start, line.length, 'doc-link');
        else metadata(line, start, emit);
        return;
    }
    const field = /^([\p{L}_][\p{L}\p{N}_-]*)\s*:(?![:/])/u.exec(line);
    if (field) {
        emit(0, field[1].length, 'doc-key');
        emit(field[0].length - 1, field[0].length, 'doc-marker');
        if (/^(case|stdin|argv|stdout|stderr|ret|exit_code|diag_codes?|diag_spans?)$/.test(field[1])) {
            metadata(line, field[0].length, emit);
        } else {
            inline(line, field[0].length, emit, 'comment');
        }
        return;
    }
    const marker = /^(#{1,6}|[-+*>]|\d+\.)(?=\s|$)/.exec(line);
    const heading = marker?.[0][0] === '#';
    if (marker) emit(0, marker[0].length, heading ? 'doc-marker' : 'doc-list');
    inline(line, marker?.[0].length ?? 0, emit, heading ? 'doc-heading' : 'comment');
}

function exampleType(type: EditorTokenType): DocType {
    switch (type) {
        case 'keyword': return 'doc-keyword';
        case 'type': case 'type-constructor': case 'namespace': case 'literal-void': case 'literal-unit': return 'doc-type';
        case 'literal-number': case 'literal-bool': return 'doc-number';
        case 'literal-string': case 'literal-char': return 'doc-string';
        case 'function': return 'doc-function';
        case 'operator': case 'punctuation': return 'doc-marker';
        case 'comment': return 'comment';
        default: return 'doc-code';
    }
}

// 入力中と解析後に同じ分類を適用する。コンパイラのトークン番号と参照位置は保持し、
// 描画用の範囲だけをコメント内の構造に沿って分割する。位置はすべて UTF-16 の添字とする。
export function highlightDocumentation(text: string, tokens: EditorToken[], from = 0): EditorToken[] {
    let result: EditorToken[] | undefined;
    let fence = '';
    let nepl = false;
    let previousEnd = 0;
    let indent = 0;
    for (let i = from; i < tokens.length; i++) {
        const token = tokens[i];
        const { startIndex: start, endIndex: end } = token;
        if (token.type !== 'comment' || !docMarker(text, start)) {
            result?.push(token);
            continue;
        }
        const output = result ??= tokens.slice(0, i);
        if (fence) {
            const gap = /^(?:\r?\n[ \t]*(?:\/\/[^\r\n]*)?)*\r?\n([ \t]*)$/.exec(text.slice(previousEnd, start));
            if (!gap || gap[1].length !== indent) fence = '';
        }
        previousEnd = end;
        const hidden = text[start + 3] === '|';
        const markerEnd = start + (hidden ? 4 : 3);
        output.push({ startIndex: start, endIndex: markerEnd, type: 'doc-marker' });
        let body = markerEnd;
        while (body < end && (text[body] === ' ' || text[body] === '\t')) body++;
        if (body === end) continue;
        const line = text.slice(body, end);
        const emit: Emit = (a, b, type) => {
            if (b > a) output.push({ startIndex: body + a, endIndex: body + b, type });
        };
        const marker = /^(`{3,}|~{3,})(.*)$/.exec(line);
        if (marker && (!fence || marker[1].startsWith(fence) && !marker[2].trim())) {
            // コードに続く行末コメントは、次の宣言の文書に含めない。
            const lineStart = start === 0 ? 0 : text.lastIndexOf('\n', start - 1) + 1;
            fence = !fence && commentOrBlankLine(text, lineStart) ? marker[1] : '';
            indent = start - lineStart;
            nepl = /^nepl(?:g2)?\b/.test(marker[2].trim());
            emit(0, marker[1].length, 'doc-marker');
            emit(marker[1].length, line.length, 'doc-option');
        } else if (fence ? nepl : hidden) {
            const code: EditorToken[] = [];
            scanLine(text, body, end, code);
            let offset = body;
            const gap = (to: number) => {
                if (offset < to && /\S/.test(text.slice(offset, to))) emit(offset - body, to - body, 'doc-code');
            };
            for (const item of code) {
                gap(item.startIndex);
                output.push({ ...item, type: exampleType(item.type) });
                offset = item.endIndex;
            }
            gap(end);
        } else if (fence) {
            emit(0, line.length, 'doc-code');
        } else {
            documentationLine(line, emit);
        }
    }
    return result ?? tokens;
}

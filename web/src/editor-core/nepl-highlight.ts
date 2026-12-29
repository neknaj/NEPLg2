import type { EditorToken, EditorTokenType } from './language-analysis.js';

const OPERATOR_TOKEN_KINDS = new Set([
    'Ampersand',
    'Arrow',
    'Backslash',
    'Equals',
    'Minus',
    'PathSep',
    'Percent',
    'Pipe',
    'Plus',
    'Slash',
    'Star',
]);

const PUNCTUATION_TOKEN_KINDS = new Set([
    'Colon',
    'Comma',
    'Dot',
    'LAngle',
    'LBrace',
    'LBracket',
    'LParen',
    'RAngle',
    'RBrace',
    'RBracket',
    'RParen',
    'Semicolon',
    'UnitLiteral',
]);

const IDENT_KEYWORDS = new Set([
    'as',
    'block',
    'cond',
    'do',
    'else',
    'enum',
    'fn',
    'for',
    'if',
    'impl',
    'impure',
    'let',
    'match',
    'mlstr',
    'mut',
    'noshadow',
    'pub',
    'set',
    'struct',
    'then',
    'trait',
    'Tuple',
    'while',
]);

// 組み込み型、バックエンドが認識する型、core/math/int128 の整数型。
const TYPE_NAMES = new Set([
    'bool',
    'char',
    'f32',
    'f64',
    'i32',
    'i64',
    'i128',
    'never',
    'str',
    'u8',
    'u32',
    'u64',
    'u128',
]);

function isUppercaseIdentifier(value?: string): boolean {
    if (!value || value.length === 0) {
        return false;
    }
    const first = value.codePointAt(0);
    return first != null && first >= 65 && first <= 90;
}

export function normalizeTokenType(kind?: string, value?: string): EditorTokenType {
    if (!kind) {
        return 'default';
    }
    if (kind.startsWith('Kw') || kind.startsWith('Dir') || kind === 'At') return 'keyword';
    if (kind === 'VoidMarker') return 'literal-void';
    if (kind === 'UnitLiteral') return 'literal-unit';
    if (kind.includes('String') || kind.includes('Mlstr')) return 'literal-string';
    if (kind.includes('CharLiteral')) return 'literal-char';
    if (kind.includes('BoolLiteral')) return 'literal-bool';
    if (kind.includes('IntLiteral') || kind.includes('FloatLiteral')) return 'literal-number';
    if (kind.includes('Comment')) return 'comment';
    if (kind === 'Ident' && IDENT_KEYWORDS.has(value ?? '')) return 'keyword';
    if (kind === 'Ident' && value === 'void') return 'literal-void';
    if (kind === 'Ident' && value === 'unit') return 'literal-unit';
    if (kind === 'Ident' && (TYPE_NAMES.has(value ?? '') || isUppercaseIdentifier(value))) return 'type';
    if (kind === 'Ident') return 'variable';
    if (OPERATOR_TOKEN_KINDS.has(kind)) return 'operator';
    if (PUNCTUATION_TOKEN_KINDS.has(kind)) return 'punctuation';
    return 'default';
}

function quotedEnd(text: string, start: number, end: number): number {
    let i = start + 1;
    while (i < end) {
        const next = text[i++];
        if (next === text[start]) break;
        if (next === '\\' && i < end) i += 1;
    }
    return i;
}

// 入力中の強調表示と、コンパイル指令の引数の表示に同じ字句規則を使う。
// NEPL の引用符とコメントは行内で完結し、複行文字列は各行に ##: を持つ。
// 位置は Canvas と同じ UTF-16 の添字で保持し、未入力の閉じ引用符も許容する。
export function scanLine(text: string, start: number, end: number, output: EditorToken[]): void {
    let i = start;
    let previous = '';
    let declaration = false;
    let directive = false;
    while (i < end) {
        const ch = text[i];
        if (/\s/.test(ch)) {
            i += 1;
            continue;
        }
        const from = i;
        i += 1;
        let type: EditorTokenType;
        if (ch === '/' && text[i] === '/') {
            type = 'comment';
            i = end;
        } else if (ch === '#' && !previous && text.startsWith('##:', from)) {
            type = 'literal-string';
            i = end;
        } else if (ch === '"' || ch === "'") {
            i = quotedEnd(text, from, end);
            type = ch === '"' ? 'literal-string' : 'literal-char';
        } else if (ch === '#' || ch === '@') {
            if (ch === '#' || directive) {
                while (i < end && /[A-Za-z0-9_-]/.test(text[i])) i += 1;
            }
            if (ch === '#') directive = text.slice(from, i) !== '#intrinsic';
            type = 'keyword';
        } else if (/[0-9]/.test(ch)) {
            if (ch === '0' && i < end && /[bBoOxX]/.test(text[i])) {
                while (i < end && /[A-Za-z0-9_]/.test(text[i])) i += 1;
            } else {
                while (i < end && /[0-9]/.test(text[i])) i += 1;
                if (i < end && text[i] === '.') {
                    i += 1;
                    while (i < end && /[0-9]/.test(text[i])) i += 1;
                }
            }
            type = 'literal-number';
        } else if (/[A-Za-z_]/.test(ch)) {
            while (i < end && /[A-Za-z0-9_]/.test(text[i])) i += 1;
            const word = text.slice(from, i);
            type = word === 'true' || word === 'false' ? 'literal-bool' : normalizeTokenType('Ident', word);
            if (i + 1 < end && text.startsWith('::', i)) type = 'namespace';
            else if ((declaration && word !== 'noshadow') || previous === '@') type = 'function';
            else if ((word === 'fn' && previous && previous !== 'pub') || (word === 'impure' && previous === '%')) type = 'type-constructor';
            else if (previous === '::') type = 'constant';
            else if (type === 'variable' && previous === '%') type = 'type';
        } else if ((ch === ':' && text[i] === ':') || (ch === '|' && text[i] === '>')) {
            i += 1;
            type = 'operator';
        } else if (ch === '-' || ch === '*') {
            let next = i;
            while (next < end && /[ \t]/.test(text[next])) next++;
            if (next < end && text[next] === '>') i = next + 1;
            type = 'operator';
        } else if ('&=%\\'.includes(ch) || directive && '|+/!'.includes(ch)) {
            type = 'operator';
        } else if ('():;,.<>'.includes(ch) || directive && '[]{}'.includes(ch)) {
            type = 'punctuation';
        } else {
            continue;
        }
        const word = text.slice(from, i);
        declaration = word === 'fn' && (!previous || previous === 'pub')
            || declaration && word === 'noshadow';
        previous = word;
        output.push({ startIndex: from, endIndex: i, type });
    }
}

// #wasm と #llvmir の本体は NEPL の識別子や数値に分けない。
// 字句解析器と同じく、引用符の外の // だけを行末コメントとする。
function scanRawLine(text: string, start: number, end: number, output: EditorToken[]): void {
    let i = start;
    while (i < end && !text.startsWith('//', i)) {
        i = text[i] === '"' || text[i] === "'" ? quotedEnd(text, i, end) : i + 1;
    }
    if (start < i) output.push({ startIndex: start, endIndex: i, type: 'default' });
    if (i < end) output.push({ startIndex: i, endIndex: end, type: 'comment' });
}

export function containsRawBlock(text: string): boolean {
    return /(?:^|\n)[ \t]*#[ \t]*(?:wasm|llvmir)\b/.test(text);
}

export function highlightLines(text: string, start: number, end: number, output: EditorToken[]): void {
    let indentWidth = 4;
    let rawIndent: number | null = null;
    while (start < end) {
        const newline = text.indexOf('\n', start);
        const limit = newline < 0 || newline > end ? end : newline;
        const lineEnd = limit - Number(text[limit - 1] === '\r');
        let first = start;
        let indent = 0;
        while (first < lineEnd && (text[first] === ' ' || text[first] === '\t')) {
            indent += text[first++] === '\t' ? indentWidth : 1;
        }
        if (first < lineEnd && !text.startsWith('//', first)) {
            if (rawIndent !== null && indent < rawIndent) rawIndent = null;
            if (rawIndent !== null) {
                scanRawLine(text, first, lineEnd, output);
                start = limit + 1;
                continue;
            }
            if (text[first] === '#') {
                const header = text.slice(first, lineEnd);
                if (/^#[ \t]*(?:wasm|llvmir)\b/.test(header)) rawIndent = indent + indentWidth;
                const width = /^#[ \t]*indent[ \t]+([0-9]+)\s*(?:\/\/|$)/.exec(header);
                if (width) indentWidth = Math.max(1, Number(width[1]));
            }
        }
        scanLine(text, first, lineEnd, output);
        start = limit + 1;
    }
}

// #entry の字句範囲は名前だけであり、#intrinsic は引数が別の字句となる。
// 通常の指令は行全体から復元し、引数に隣接するコメントも一度だけ取り込む。
export function highlightDirective(text: string, tokenStart: number, tokenEnd: number, kind: string, output: EditorToken[]): number {
    const start = tokenStart === 0 ? 0 : text.lastIndexOf('\n', tokenStart - 1) + 1;
    const newline = text.indexOf('\n', tokenStart);
    const end = kind === 'DirIntrinsic' ? tokenEnd : newline < 0 ? text.length : newline;
    highlightLines(text, start, end, output);
    return end;
}

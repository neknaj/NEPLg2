import type {
    AnalysisReference, AnalysisSpan, AnalysisToken, AnalysisTokenResolution, AnalysisTreeNode, Occurrence, TokenInsight,
} from './language-analysis.js';

type TokenSpan = TokenInsight['tokenSpan'];
type MapSpan = (span?: AnalysisSpan) => TokenSpan | null;
type Hit = { tokenIndex: number; token: AnalysisToken; span: TokenSpan };

export function byTokenIndex<T extends { token_index?: number }>(items: T[] | undefined): Map<number, T> {
    const output = new Map<number, T>();
    if (Array.isArray(items)) {
        for (const item of items) {
            const index = Number(item?.token_index);
            if (Number.isFinite(index) && !output.has(index)) output.set(index, item);
        }
    }
    return output;
}

// 行末の文書コメントが行内の通常の字句より先に格納されることがある。
// 表示位置で整列しても、型と名前解決の照合には元の字句番号を使う。
export function indexTokens(tokens: AnalysisToken[], mapSpan: MapSpan) {
    const hits: Hit[] = [];
    let ordered = true;
    for (let tokenIndex = 0; tokenIndex < tokens.length; tokenIndex++) {
        const token = tokens[tokenIndex];
        const span = mapSpan(token?.span);
        if (!span || span.startIndex >= span.endIndex) continue;
        if (hits.length && hits[hits.length - 1].span.endIndex > span.startIndex) ordered = false;
        hits.push({ tokenIndex, token, span });
    }
    const sorted = ordered ? hits : hits.slice().sort((a, b) => a.span.startIndex - b.span.startIndex);
    if (!ordered && sorted.some((hit, i) => i && sorted[i - 1].span.endIndex > hit.span.startIndex)) {
        // 範囲が重なる解析結果では、最初に現れた字句を選ぶ規則を保つ。
        return (index: number) => hits.find(({ span }) => index >= span.startIndex && index < span.endIndex) ?? null;
    }
    return (index: number) => {
        let lo = 0;
        let hi = sorted.length;
        while (lo < hi) {
            const mid = Math.floor((lo + hi) / 2);
            if (sorted[mid].span.endIndex <= index) lo = mid + 1;
            else hi = mid;
        }
        const hit = sorted[lo];
        return hit && index >= hit.span.startIndex ? hit : null;
    };
}

function append<K, V>(index: Map<K, V[]>, key: K, value: V): void {
    const group = index.get(key);
    if (group) group.push(value);
    else index.set(key, [value]);
}

// 同じ綴りを持つ別の定義を混ぜない。未解決の名前だけを名前で照合する。
export function indexReferences(
    references: AnalysisReference[], resolutions: Iterable<AnalysisTokenResolution>, mapSpan: MapSpan,
) {
    // 名前解決で先頭に並ぶ候補と、型検査で選んだオーバーロードは異なることがある。
    // 修飾名の一部分を指す字句でも、名前全体の参照範囲で各呼び出しを照合する。
    const selected = new Map<string, number>();
    const key = (span: TokenSpan, name?: string) => String(span.startIndex) + ':' + span.endIndex + ':' + name;
    for (const resolution of resolutions) {
        if (!resolution.ref_span || resolution.resolved_def_id == null) continue;
        const span = mapSpan(resolution.ref_span);
        if (span) selected.set(key(span, resolution.name), resolution.resolved_def_id);
    }
    const byId = new Map<number, Occurrence[]>();
    const byName = new Map<string, Occurrence[]>();
    for (const reference of references) {
        const span = mapSpan(reference?.span);
        if (!span) continue;
        const range = { startIndex: span.startIndex, endIndex: span.endIndex };
        const id = selected.get(key(span, reference.name)) ?? reference.resolved_def_id;
        if (id != null) append(byId, id, range);
        if (reference.name) append(byName, reference.name, range);
    }
    return (id: number | null, name?: string): Occurrence[] => {
        const ranges = id != null ? byId.get(id) : name ? byName.get(name) : undefined;
        return ranges ? ranges.map(range => ({ ...range })) : [];
    };
}

export function walkAnalysisNodes(node: unknown, visit: (value: AnalysisTreeNode) => void): void {
    if (!node || typeof node !== 'object') return;
    if (!Array.isArray(node)) visit(node as AnalysisTreeNode);
    for (const value of Object.values(node)) {
        if (value && typeof value === 'object') walkAnalysisNodes(value, visit);
    }
}

// 同じ位置から始まる式では、対象の字句よりも長い最短の式を表示する。
export function indexExpressions(root: AnalysisTreeNode, mapSpan: MapSpan) {
    const ends = new Map<number, number[]>();
    walkAnalysisNodes(root, node => {
        if (!node.span) return;
        const span = mapSpan(node.span);
        if (span && span.endIndex > span.startIndex) append(ends, span.startIndex, span.endIndex);
    });
    for (const group of ends.values()) group.sort((a, b) => a - b);
    return (token: TokenSpan) => {
        const group = ends.get(token.startIndex);
        if (!group) return null;
        let lo = 0;
        let hi = group.length;
        while (lo < hi) {
            const mid = Math.floor((lo + hi) / 2);
            if (group[mid] <= token.endIndex) lo = mid + 1;
            else hi = mid;
        }
        return lo < group.length ? { start: token.startIndex, end: group[lo] } : null;
    };
}

import { byTokenIndex, indexExpressions, indexReferences, indexTokens, walkAnalysisNodes } from './analysis-indices.js';
import { DOCUMENTATION_TYPES, documentationEditRange, highlightDocumentation } from './documentation-highlight.js';
import { containsRawBlock, highlightDirective, highlightLines, normalizeTokenType } from './nepl-highlight.js';

export type AnalysisSpan = {
    file_id?: number;
    file_path?: string;
    filePath?: string;
    path?: string;
    start?: number;
    end?: number;
    start_line?: number;
    start_col?: number;
    end_line?: number;
    end_col?: number;
};

export type AnalysisDiagnostic = {
    span?: AnalysisSpan;
    primary?: AnalysisSpan;
    secondary?: Array<{
        span?: AnalysisSpan;
        message?: string | null;
    }>;
    notes?: string[];
    helps?: string[];
    severity?: string;
    code?: string | null;
    code_message?: string | null;
    message?: string;
    stage?: string;
};

export type AnalysisToken = {
    kind?: string;
    debug?: string;
    value?: string;
    span?: AnalysisSpan;
};

export type AnalysisDefinition = {
    id?: number;
    name?: string;
    kind?: string;
    span?: AnalysisSpan;
};

export type AnalysisReference = {
    name?: string;
    span?: AnalysisSpan;
    resolved_def_id?: number | null;
    candidate_def_ids?: number[];
};

export type AnalysisTokenResolution = {
    token_index?: number;
    name?: string;
    span?: AnalysisSpan;
    ref_span?: AnalysisSpan | null;
    resolved_def_id?: number | null;
    resolved_definition?: AnalysisDefinition | null;
    candidate_def_ids?: number[];
    candidate_definitions?: AnalysisDefinition[];
};

export type AnalysisTokenSemantic = {
    token_index?: number;
    inferred_type?: string | null;
    expr_span?: AnalysisSpan | null;
    expression_range?: AnalysisSpan | null;
    arg_index?: number | null;
    arg_span?: AnalysisSpan | null;
    arg_range?: AnalysisSpan | null;
};

export type AnalysisTokenClassification = {
    token_index?: number;
    category?: EditorTokenType | string | null;
    role?: string | null;
    span?: AnalysisSpan | null;
    enclosing_span?: AnalysisSpan | null;
};

export type AnalysisTreeNode = {
    kind?: string;
    span?: AnalysisSpan;
    [key: string]: unknown;
};

export type LanguageAnalysisSnapshot = {
    path?: string | null;
    sourcePath?: string | null;
    activePath?: string | null;
    lex?: {
        tokens?: AnalysisToken[];
        diagnostics?: AnalysisDiagnostic[];
    } | null;
    parse?: {
        module?: { root?: AnalysisTreeNode | null } | null;
        diagnostics?: AnalysisDiagnostic[];
        lex_diagnostics?: AnalysisDiagnostic[];
    } | null;
    resolve?: {
        definitions?: AnalysisDefinition[];
        references?: AnalysisReference[];
        diagnostics?: AnalysisDiagnostic[];
        by_name?: Record<string, unknown>;
    } | null;
    semantics?: {
        diagnostics?: AnalysisDiagnostic[];
        token_resolution?: AnalysisTokenResolution[];
        token_semantics?: AnalysisTokenSemantic[];
        token_classifications?: AnalysisTokenClassification[];
        syntax_ranges?: Array<{
            kind?: string;
            role?: string;
            span?: AnalysisSpan | null;
            inner_span?: AnalysisSpan | null;
        }>;
    } | null;
};

export type EditorTokenType =
    | 'keyword'
    | 'string'
    | 'literal-string'
    | 'literal-char'
    | 'comment'
    | typeof DOCUMENTATION_TYPES[number]
    | 'function'
    | 'number'
    | 'literal-number'
    | 'boolean'
    | 'literal-bool'
    | 'literal-unit'
    | 'literal-void'
    | 'operator'
    | 'regex'
    | 'property'
    | 'punctuation'
    | 'variable'
    | 'constant'
    | 'namespace'
    | 'type'
    | 'type-constructor'
    | 'heading'
    | 'bold'
    | 'italic'
    | 'list'
    | 'link'
    | 'inline-code'
    | 'code-block'
    | 'default';

export type EditorToken = {
    startIndex: number;
    endIndex: number;
    type: EditorTokenType;
};

export type EditorDiagnosticLabel = {
    message: string;
    range: { startIndex: number; endIndex: number } | null;
    location: string | null;
};

export type EditorDiagnostic = {
    startIndex: number;
    endIndex: number;
    code: string | null;
    codeMessage: string | null;
    message: string;
    secondary?: EditorDiagnosticLabel[];
    notes?: string[];
    helps?: string[];
    severity: 'error' | 'warning';
};

export type EditorFoldingRange = {
    startLine: number;
    endLine: number;
    placeholder: string;
};

export type EditorSemanticToken = {
    tokenIndex: number;
    inferredType: string | null;
    exprSpan: { start: number; end: number };
    argIndex: number | null;
    argSpan: { start: number; end: number } | null;
};

export type EditorInlayHint = {
    kind: 'type';
    position: number;
    label: string;
    exprSpan: { start: number; end: number };
};

export type EditorAnalysisMetadata = {
    path: string | null;
    documentVersion: number;
    sourcePath: string | null;
    sourceDocumentVersion: number;
    analysisVersion: number;
    freshness: 'empty' | 'provisional' | 'fresh';
    isFresh: boolean;
};

export type EditorUpdatePayload = {
    tokens: EditorToken[];
    semanticHighlightTokens: EditorToken[];
    diagnostics: EditorDiagnostic[];
    foldingRanges: EditorFoldingRange[];
    semanticTokens: EditorSemanticToken[];
    inlayHints: EditorInlayHint[];
    config: {
        highlightWhitespace: boolean;
        highlightIndent: boolean;
    };
    analysis?: EditorAnalysisMetadata;
};

type TextDiff = {
    start: number;
    previousEnd: number;
    nextEnd: number;
    delta: number;
    insertedText: string;
    removedText: string;
};

export type DefinitionCandidate = {
    id?: number;
    name?: string;
    kind?: string;
    span?: AnalysisSpan | null;
    filePath?: string | null;
};

export type TokenInsight = {
    tokenIndex: number;
    tokenKind: string;
    tokenSpan: {
        startIndex: number;
        endIndex: number;
        startLine: number;
        startCol: number;
        endLine: number;
        endCol: number;
    };
    inferredType: string | null;
    exprSpan: { start?: number; end?: number } | null;
    argIndex: number | null;
    argSpan: { start?: number; end?: number } | null;
    resolvedDefId: number | null;
    candidateDefIds: number[];
    definitionCandidates: DefinitionCandidate[];
    resolvedDefinition: DefinitionCandidate | null;
};

export type HoverInfo = {
    content: string;
    startIndex: number;
    endIndex: number;
};

export type DefinitionLocation = {
    targetIndex: number;
    targetPath?: string | null;
    targetRange?: {
        startIndex: number;
        endIndex: number;
    } | null;
    targetByteRange?: {
        startByte: number;
        endByte: number;
    } | null;
    targetSpan?: AnalysisSpan | null;
    isCrossFile?: boolean;
};

export type AnalysisTextRange = {
    startIndex: number;
    endIndex: number;
};

export type Occurrence = {
    startIndex: number;
    endIndex: number;
};

type OffsetMaps = {
    lineStarts: number[];
    byteOffsets: number[];
    supplementaryColumns: Map<number, number[]>;
};

type PreparedLanguageAnalysis = {
    text: string;
    snapshot: LanguageAnalysisSnapshot;
    activePath: string | null;
    offsets: OffsetMaps;
    definitionById: Map<number, AnalysisDefinition>;
    resolutionByIndex: Map<number, AnalysisTokenResolution>;
    semanticByIndex?: Map<number, AnalysisTokenSemantic>;
    tokenAt?: ReturnType<typeof indexTokens>;
    occurrences?: ReturnType<typeof indexReferences>;
    expressionAt?: ReturnType<typeof indexExpressions>;
};

type MappedAnalysisSpan = {
    startIndex: number;
    endIndex: number;
    startLine: number;
    startCol: number;
    endLine: number;
    endCol: number;
    filePath: string | null;
};

function analysisArray<T>(value: T[] | null | undefined): T[] {
    return Array.isArray(value) ? value : [];
}

function optionalString(value: unknown): string | null {
    return typeof value === 'string' && value.length > 0 ? value : null;
}

function normalizeAnalysisPath(value: unknown): string | null {
    if (typeof value !== 'string') {
        return null;
    }
    const trimmed = value.trim();
    if (!trimmed) {
        return null;
    }
    let normalized = trimmed.replace(/\\/g, '/');
    while (normalized.length > 1 && normalized.endsWith('/')) {
        normalized = normalized.slice(0, -1);
    }
    return normalized;
}

function analysisPathsEqual(left: string | null, right: string | null): boolean {
    const normalizedLeft = normalizeAnalysisPath(left);
    const normalizedRight = normalizeAnalysisPath(right);
    return normalizedLeft != null && normalizedRight != null && normalizedLeft === normalizedRight;
}

function activePathFromSnapshot(snapshot: LanguageAnalysisSnapshot): string | null {
    return normalizeAnalysisPath(snapshot.activePath)
        ?? normalizeAnalysisPath(snapshot.sourcePath)
        ?? normalizeAnalysisPath(snapshot.path);
}

function spanFilePath(span?: AnalysisSpan | null): string | null {
    if (!span) {
        return null;
    }
    return normalizeAnalysisPath(span.file_path)
        ?? normalizeAnalysisPath(span.filePath)
        ?? normalizeAnalysisPath(span.path);
}

function spanBelongsToActivePath(prepared: PreparedLanguageAnalysis, span?: AnalysisSpan | null): boolean {
    const filePath = spanFilePath(span);
    if (!filePath || !prepared.activePath) {
        return true;
    }
    return analysisPathsEqual(filePath, prepared.activePath);
}

function diagnosticPrimarySpan(diagnostic?: AnalysisDiagnostic | null): AnalysisSpan | null {
    return diagnostic?.primary ?? diagnostic?.span ?? null;
}

function buildOffsetMaps(text: string): OffsetMaps {
    const lineStarts = [0];
    const supplementaryColumns = new Map<number, number[]>();
    const byteOffsets = new Array<number>(text.length + 1);
    byteOffsets[0] = 0;

    let index = 0;
    let bytes = 0;
    while (index < text.length) {
        const codePoint = text.codePointAt(index) ?? 0;
        const charLength = codePoint > 0xffff ? 2 : 1;
        if (charLength === 2) {
            // 低位サロゲートは UTF-8 の文字境界に対応しない。文字の開始側に寄せて、
            // 文字の終端を探したときには必ず 2 符号単位の後を返す。
            byteOffsets[index + 1] = bytes;
            const line = lineStarts.length - 1;
            let columns = supplementaryColumns.get(line);
            if (!columns) {
                columns = [];
                supplementaryColumns.set(line, columns);
            }
            columns.push(index - lineStarts[line] - columns.length);
        }
        if (codePoint <= 0x7f) bytes += 1;
        else if (codePoint <= 0x7ff) bytes += 2;
        else if (codePoint <= 0xffff) bytes += 3;
        else bytes += 4;

        const nextIndex = index + charLength;
        byteOffsets[nextIndex] = bytes;
        if (codePoint === 10) {
            lineStarts.push(nextIndex);
        }
        index = nextIndex;
    }
    return { lineStarts, byteOffsets, supplementaryColumns };
}

function diffTexts(previousText: string, nextText: string): TextDiff | null {
    if (previousText === nextText) {
        return null;
    }
    let start = 0;
    while (start < previousText.length && start < nextText.length && previousText[start] === nextText[start]) {
        start += 1;
    }
    let previousEnd = previousText.length;
    let nextEnd = nextText.length;
    while (previousEnd > start && nextEnd > start && previousText[previousEnd - 1] === nextText[nextEnd - 1]) {
        previousEnd -= 1;
        nextEnd -= 1;
    }
    return {
        start,
        previousEnd,
        nextEnd,
        delta: nextText.length - previousText.length,
        insertedText: nextText.slice(start, nextEnd),
        removedText: previousText.slice(start, previousEnd),
    };
}

function countNewlines(text: string): number {
    let count = 0;
    for (let index = 0; index < text.length; index += 1) {
        if (text.charCodeAt(index) === 10) {
            count += 1;
        }
    }
    return count;
}

function lineInfoAt(offsets: OffsetMaps, textLength: number, index: number): { line: number; lineStart: number; lineEnd: number } {
    let line = 0;
    while (line + 1 < offsets.lineStarts.length && offsets.lineStarts[line + 1] <= index) {
        line += 1;
    }
    return {
        line,
        lineStart: offsets.lineStarts[line],
        lineEnd: line + 1 < offsets.lineStarts.length ? offsets.lineStarts[line + 1] - 1 : textLength,
    };
}

function remapIndex(index: number, affectedStart: number, affectedEnd: number, delta: number): number | null {
    if (!Number.isFinite(index)) {
        return null;
    }
    if (index <= affectedStart) {
        return index;
    }
    if (index >= affectedEnd) {
        return index + delta;
    }
    return null;
}

function lineColToIndex(text: string, offsets: OffsetMaps, line?: number, col?: number): number | null {
    if (!Number.isFinite(line) || !Number.isFinite(col) || (line ?? 0) < 0 || (col ?? 0) < 0) {
        return null;
    }
    const lineIndex = Math.trunc(line ?? 0);
    const colIndex = Math.trunc(col ?? 0);
    if (lineIndex >= offsets.lineStarts.length) {
        return null;
    }

    const start = offsets.lineStarts[lineIndex];
    const lineEnd = lineIndex + 1 < offsets.lineStarts.length ? offsets.lineStarts[lineIndex + 1] - 1 : text.length;
    // Rust 版の列は Unicode スカラー値の個数である。補助平面の文字だけが
    // UTF-16 の 2 符号単位を占めるため、同じ行を字句のたびに読み直す必要はない。
    const columns = offsets.supplementaryColumns.get(lineIndex);
    const extra = columns ? lowerBound(columns, colIndex) : 0;
    return Math.min(lineEnd, start + colIndex + extra);
}

function lowerBound(values: number[], value: number): number {
    let low = 0;
    let high = values.length;
    while (low < high) {
        const mid = Math.floor((low + high) / 2);
        if (values[mid] < value) {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    return low;
}

function byteOffsetToIndex(offsets: OffsetMaps, byteOffset?: number): number {
    const value = Number(byteOffset ?? 0);
    if (!Number.isFinite(value) || value <= 0) return 0;
    const bytes = offsets.byteOffsets;
    const index = lowerBound(bytes, value);
    if (bytes[index] === value) return index;
    const previous = index - 1;
    return bytes[previous] === bytes[previous - 1] ? previous - 1 : previous;
}

function unwrapSpan(source?: { span?: AnalysisSpan } | AnalysisSpan | null): AnalysisSpan | null {
    if (!source) {
        return null;
    }
    const maybeWrapped = source as { span?: AnalysisSpan };
    if (Object.prototype.hasOwnProperty.call(maybeWrapped, 'span')) {
        return maybeWrapped.span ?? null;
    }
    return source as AnalysisSpan;
}

function spanFromPrepared(prepared: PreparedLanguageAnalysis, source?: { span?: AnalysisSpan } | AnalysisSpan | null): MappedAnalysisSpan | null {
    const span = unwrapSpan(source);
    if (!span) {
        return null;
    }
    if (!spanBelongsToActivePath(prepared, span)) {
        return null;
    }

    const fromLineColStart = lineColToIndex(prepared.text, prepared.offsets, span.start_line, span.start_col);
    const fromLineColEnd = lineColToIndex(prepared.text, prepared.offsets, span.end_line, span.end_col);
    const startIndex = fromLineColStart ?? byteOffsetToIndex(prepared.offsets, span.start);
    const endIndex = fromLineColEnd ?? byteOffsetToIndex(prepared.offsets, span.end);

    return {
        startIndex,
        endIndex,
        startLine: Number(span.start_line ?? 0),
        startCol: Number(span.start_col ?? 0),
        endLine: Number(span.end_line ?? 0),
        endCol: Number(span.end_col ?? 0),
        filePath: spanFilePath(span),
    };
}

function rangeFromPrepared(prepared: PreparedLanguageAnalysis, source?: { span?: AnalysisSpan } | AnalysisSpan | null): { start: number; end: number } | null {
    const span = spanFromPrepared(prepared, source);
    if (!span || span.endIndex < span.startIndex) {
        return null;
    }
    return { start: span.startIndex, end: span.endIndex };
}

function rawByteRangeFromSpan(span?: AnalysisSpan | null): { startByte: number; endByte: number } | null {
    if (!span) {
        return null;
    }
    const start = Number(span.start ?? 0);
    const end = Number(span.end ?? start);
    if (!Number.isFinite(start) || !Number.isFinite(end)) {
        return null;
    }
    return {
        startByte: Math.max(0, Math.trunc(start)),
        endByte: Math.max(Math.max(0, Math.trunc(start)), Math.trunc(end)),
    };
}

function normalizeSeverity(severity?: string): 'error' | 'warning' {
    return String(severity ?? 'error').toLowerCase().includes('warn') ? 'warning' : 'error';
}

function prepareAnalysis(text: string, snapshot?: LanguageAnalysisSnapshot | null): PreparedLanguageAnalysis {
    const safeSnapshot = snapshot ?? {};
    const activePath = activePathFromSnapshot(safeSnapshot);
    const definitions = analysisArray(safeSnapshot.resolve?.definitions);
    const definitionById = new Map<number, AnalysisDefinition>();
    for (const definition of definitions) {
        if (Number.isFinite(definition?.id)) {
            definitionById.set(Number(definition?.id), definition as AnalysisDefinition);
        }
    }
    return {
        text,
        snapshot: safeSnapshot,
        activePath,
        offsets: buildOffsetMaps(text),
        definitionById,
        resolutionByIndex: byTokenIndex(safeSnapshot.semantics?.token_resolution),
    };
}

function tokenResolutionAt(prepared: PreparedLanguageAnalysis, tokenIndex: number): AnalysisTokenResolution | null {
    return prepared.resolutionByIndex.get(tokenIndex) ?? null;
}

function tokenSemanticAt(prepared: PreparedLanguageAnalysis, tokenIndex: number): AnalysisTokenSemantic | null {
    prepared.semanticByIndex ??= byTokenIndex(prepared.snapshot.semantics?.token_semantics);
    return prepared.semanticByIndex.get(tokenIndex) ?? null;
}

const EDITOR_TOKEN_TYPE_VALUES = new Set<EditorTokenType>([
    'keyword',
    'string',
    'literal-string',
    'literal-char',
    'comment',
    ...DOCUMENTATION_TYPES,
    'function',
    'number',
    'literal-number',
    'boolean',
    'literal-bool',
    'literal-unit',
    'literal-void',
    'operator',
    'regex',
    'property',
    'punctuation',
    'variable',
    'constant',
    'namespace',
    'type',
    'type-constructor',
    'heading',
    'bold',
    'italic',
    'list',
    'link',
    'inline-code',
    'code-block',
    'default',
]);

function normalizeEditorTokenType(value: unknown): EditorTokenType | null {
    return typeof value === 'string' && EDITOR_TOKEN_TYPE_VALUES.has(value as EditorTokenType)
        ? value as EditorTokenType
        : null;
}

function editorTokenTypeForDefinitionKind(kind?: string | null): EditorTokenType | null {
    switch (kind) {
        case 'fn':
        case 'fn_alias':
            return 'function';
        case 'struct':
        case 'enum':
        case 'trait':
            return 'type';
        case 'let_hoisted':
            return 'constant';
        case 'let_mut':
        case 'param':
        case 'match_bind':
            return 'variable';
        default:
            return null;
    }
}

function tokenAt(prepared: PreparedLanguageAnalysis, index: number) {
    prepared.tokenAt ??= indexTokens(analysisArray(prepared.snapshot.lex?.tokens),
        span => spanFromPrepared(prepared, span));
    return prepared.tokenAt(index);
}

function expressionSpanFromAst(prepared: PreparedLanguageAnalysis, tokenSpan: TokenInsight['tokenSpan']) {
    const root = prepared.snapshot.parse?.module?.root;
    if (!root) return null;
    prepared.expressionAt ??= indexExpressions(root, span => spanFromPrepared(prepared, span));
    return prepared.expressionAt(tokenSpan);
}

function resolvedDefinition(prepared: PreparedLanguageAnalysis, resolution: AnalysisTokenResolution | null) {
    return resolution?.resolved_definition
        ?? (resolution?.resolved_def_id != null ? prepared.definitionById.get(Number(resolution.resolved_def_id)) : null);
}

function definitionCandidates(prepared: PreparedLanguageAnalysis, resolution: AnalysisTokenResolution | null): DefinitionCandidate[] {
    if (!resolution) {
        return [];
    }
    const definitions = resolution.candidate_definitions?.length
        ? resolution.candidate_definitions
        : analysisArray(resolution.candidate_def_ids)
            .map((id) => prepared.definitionById.get(Number(id)))
            .filter((value): value is AnalysisDefinition => Boolean(value));
    return definitions
        .map((definition) => ({
            id: definition.id,
            name: definition.name,
            kind: definition.kind,
            span: definition.span ?? null,
            filePath: spanFilePath(definition.span),
        }));
}

// 関連箇所は同じファイル内の範囲と、他のファイルの固定位置に分ける。
// 外部の宣言位置に編集中のテキストのオフセットを適用しない。
function diagnosticLabels(prepared: PreparedLanguageAnalysis, item: AnalysisDiagnostic): EditorDiagnosticLabel[] {
    const primary = diagnosticPrimarySpan(item);
    const activePath = prepared.activePath ?? spanFilePath(primary);
    return analysisArray(item?.secondary).flatMap(label => {
        const message = optionalString(label?.message);
        if (!message) return [];
        const span = label.span;
        const path = spanFilePath(span);
        const external = path && activePath
            ? !analysisPathsEqual(path, activePath)
            : primary?.file_id != null && span?.file_id != null && span.file_id !== primary.file_id;
        const local = !external && span ? spanFromPrepared(prepared, span) : null;
        const range = local ? { startIndex: local.startIndex, endIndex: local.endIndex } : null;
        const location = external && path && span?.start_line != null && span?.start_col != null
            ? `${path}:${span.start_line + 1}:${span.start_col + 1}`
            : external ? path : null;
        return [{ message, range, location }];
    });
}

function collectDiagnostics(prepared: PreparedLanguageAnalysis): EditorDiagnostic[] {
    const output: EditorDiagnostic[] = [];
    const pushFrom = (items?: AnalysisDiagnostic[]) => {
        if (!Array.isArray(items)) {
            return;
        }
        for (const item of items) {
            const primarySpan = diagnosticPrimarySpan(item);
            if (primarySpan && !spanBelongsToActivePath(prepared, primarySpan)) {
                continue;
            }
            const span = primarySpan ? spanFromPrepared(prepared, primarySpan) : null;
            const secondary = diagnosticLabels(prepared, item);
            const notes = analysisArray(item?.notes).filter(note => typeof note === 'string');
            const helps = analysisArray(item?.helps).filter(help => typeof help === 'string');
            output.push({
                startIndex: span ? span.startIndex : 0,
                endIndex: span ? span.endIndex : 0,
                code: optionalString(item?.code),
                codeMessage: optionalString(item?.code_message),
                message: String(item?.message ?? 'diagnostic'),
                ...(secondary.length ? { secondary } : {}),
                ...(notes.length ? { notes } : {}),
                ...(helps.length ? { helps } : {}),
                severity: normalizeSeverity(item?.severity),
            });
        }
    };

    pushFrom(prepared.snapshot.lex?.diagnostics);
    pushFrom(prepared.snapshot.parse?.diagnostics);
    pushFrom(prepared.snapshot.parse?.lex_diagnostics);
    pushFrom(prepared.snapshot.resolve?.diagnostics);
    pushFrom(prepared.snapshot.semantics?.diagnostics);

    output.sort((left, right) => left.startIndex - right.startIndex || left.endIndex - right.endIndex);
    return output;
}

function buildEditorTokens(prepared: PreparedLanguageAnalysis): EditorToken[] {
    const tokens = analysisArray(prepared.snapshot.lex?.tokens);
    let directiveEnd = 0;
    const output: EditorToken[] = [];
    const skipKinds = new Set(['Indent', 'Dedent', 'Eof', 'Newline']);

    for (let tokenIndex = 0; tokenIndex < tokens.length; tokenIndex += 1) {
        const token = tokens[tokenIndex];
        const kind = String(token?.kind ?? '');
        if (skipKinds.has(kind)) {
            continue;
        }
        const span = spanFromPrepared(prepared, token);
        if (!span || span.endIndex <= span.startIndex) {
            continue;
        }

        if (span.startIndex < directiveEnd) continue;
        if (kind.startsWith('Dir')) {
            directiveEnd = highlightDirective(prepared.text, span.startIndex, span.endIndex, kind, output);
            continue;
        }

        const type = normalizeTokenType(kind, typeof token?.value === 'string' ? token.value : undefined);
        output.push({
            startIndex: span.startIndex,
            endIndex: span.endIndex,
            type,
        });
    }

    output.sort((left, right) => left.startIndex - right.startIndex || left.endIndex - right.endIndex);
    const ordered = output.filter((token, i) => i === 0 || token.startIndex >= output[i - 1].endIndex);
    return highlightDocumentation(prepared.text, ordered);
}

function buildSemanticHighlightTokens(prepared: PreparedLanguageAnalysis): EditorToken[] {
    const classifications = new Map<number, AnalysisTokenClassification>();
    for (const item of analysisArray(prepared.snapshot.semantics?.token_classifications)) {
        if (Number.isFinite(item?.token_index)) classifications.set(Number(item.token_index), item);
    }
    const tokens = analysisArray(prepared.snapshot.lex?.tokens);
    const output: EditorToken[] = [];
    const skipKinds = new Set(['Indent', 'Dedent', 'Eof', 'Newline']);

    for (let tokenIndex = 0; tokenIndex < tokens.length; tokenIndex += 1) {
        const token = tokens[tokenIndex];
        const kind = String(token?.kind ?? '');
        // DocComment の行全体を意味分類の comment で上書きすると、文書内の分類が失われる。
        if (skipKinds.has(kind) || kind.startsWith('Dir') || kind === 'DocComment') {
            continue;
        }
        const span = spanFromPrepared(prepared, token);
        if (!span || span.endIndex <= span.startIndex) {
            continue;
        }

        let type: EditorTokenType | null = null;
        const classification = classifications.get(tokenIndex);
        const classifiedType = normalizeEditorTokenType(classification?.category);
        if (classifiedType) {
            type = classifiedType;
        } else {
            const resolution = tokenResolutionAt(prepared, tokenIndex);
            type = editorTokenTypeForDefinitionKind(resolvedDefinition(prepared, resolution)?.kind);
        }
        if (!type) {
            continue;
        }

        output.push({
            startIndex: span.startIndex,
            endIndex: span.endIndex,
            type,
        });
    }

    output.sort((left, right) => left.startIndex - right.startIndex || left.endIndex - right.endIndex);
    return output;
}

function buildSemanticTokens(prepared: PreparedLanguageAnalysis): EditorSemanticToken[] {
    const semantics = analysisArray(prepared.snapshot.semantics?.token_semantics);
    const output: EditorSemanticToken[] = [];
    for (const item of semantics) {
        const exprSpan = item?.expr_span ?? item?.expression_range ?? null;
        const argSpan = item?.arg_span ?? item?.arg_range ?? null;
        const exprRange = rangeFromPrepared(prepared, exprSpan);
        if (!exprRange) {
            continue;
        }
        const argRange = argSpan ? rangeFromPrepared(prepared, argSpan) : null;
        output.push({
            tokenIndex: Number(item.token_index ?? -1),
            inferredType: item.inferred_type ?? null,
            exprSpan: exprRange,
            argIndex: Number.isInteger(item.arg_index) ? Number(item.arg_index) : null,
            argSpan: argRange,
        });
    }
    return output;
}

function buildInlayHints(prepared: PreparedLanguageAnalysis): EditorInlayHint[] {
    const semantics = analysisArray(prepared.snapshot.semantics?.token_semantics);
    const output: EditorInlayHint[] = [];
    for (const item of semantics) {
        const exprSpan = item?.expr_span ?? item?.expression_range ?? null;
        if (!exprSpan || !item?.inferred_type) {
            continue;
        }
        const exprRange = rangeFromPrepared(prepared, exprSpan);
        if (!exprRange) {
            continue;
        }
        output.push({
            kind: 'type',
            position: exprRange.start,
            label: `<${item.inferred_type}>`,
            exprSpan: exprRange,
        });
    }
    return output;
}

export function foldingRangesFromParse(parse: LanguageAnalysisSnapshot['parse']): EditorFoldingRange[] {
    const output: EditorFoldingRange[] = [];
    walkAnalysisNodes(parse?.module?.root, node => {
        if (node.kind !== 'Block' || !node.span) return;
        const startLine = Number(node.span.start_line ?? 0);
        const endLine = Number(node.span.end_line ?? 0);
        if (endLine > startLine) output.push({ startLine, endLine, placeholder: '...' });
    });
    output.sort((left, right) => left.startLine - right.startLine || left.endLine - right.endLine);
    return output;
}

export function buildEditorUpdatePayloadFromAnalysis(text: string, snapshot?: LanguageAnalysisSnapshot | null): EditorUpdatePayload {
    const prepared = prepareAnalysis(text, snapshot);
    return {
        tokens: buildEditorTokens(prepared),
        semanticHighlightTokens: buildSemanticHighlightTokens(prepared),
        diagnostics: collectDiagnostics(prepared),
        foldingRanges: foldingRangesFromParse(prepared.snapshot.parse),
        semanticTokens: buildSemanticTokens(prepared),
        inlayHints: buildInlayHints(prepared),
        config: {
            highlightWhitespace: false,
            highlightIndent: true,
        },
    };
}

// 表示に必要な字句だけを直ちに返す。編集範囲の両端を行境界に広げ、
// 結合・分割された行と、その編集の影響を受ける文書行を読み直す。
export function previewTokens(text: string, previousText?: string, previous?: EditorToken[] | null): EditorToken[] {
    let out: EditorToken[] = [];
    // 埋め込み命令の範囲は指令と後続行の字下げで決まる。指令の削除時にも
    // 表示を残さないよう、埋め込みを含む版の更新は先頭から状態を求める。
    if (previousText == null || !previous || containsRawBlock(text) || containsRawBlock(previousText)) {
        highlightLines(text, 0, text.length, out);
        return highlightDocumentation(text, out);
    }
    const diff = diffTexts(previousText, text);
    if (!diff) return previous;
    const first = diff.start === 0 ? 0 : text.lastIndexOf('\n', diff.start - 1) + 1;
    const newline = text.indexOf('\n', diff.nextEnd);
    const { start, end } = documentationEditRange(text, previousText, first, newline < 0 ? text.length : newline, diff.delta);
    const previousEnd = end - diff.delta;
    let i = 0;
    while (i < previous.length && previous[i].endIndex <= start) out.push(previous[i++]);
    const changed = out.length;
    highlightLines(text, start, end, out);
    out = highlightDocumentation(text, out, changed);
    while (i < previous.length && previous[i].startIndex < previousEnd) i++;
    for (; i < previous.length; i++) {
        const token = previous[i];
        out.push(diff.delta === 0 ? token : {
            startIndex: token.startIndex + diff.delta,
            endIndex: token.endIndex + diff.delta,
            type: token.type,
        });
    }
    return out;
}

// 解析済みの範囲が優先される。通常コメントと書きかけの字句は
// コンパイラの字句列に現れないことがあるため、同じ版の表示用字句で補う。
export function overlayTokens(base: EditorToken[], authoritative: EditorToken[]): EditorToken[] {
    if (!authoritative.length) return base;
    const out: EditorToken[] = [];
    let i = 0;
    for (const token of authoritative) {
        while (i < base.length && base[i].endIndex <= token.startIndex) out.push(base[i++]);
        while (i < base.length && base[i].startIndex < token.endIndex) i++;
        out.push(token);
    }
    while (i < base.length) out.push(base[i++]);
    return out;
}

export function remapEditorUpdatePayloadForTextChange(previousText: string, nextText: string, previousPayload?: EditorUpdatePayload | null): EditorUpdatePayload | null {
    if (!previousPayload) {
        return null;
    }
    const diff = diffTexts(previousText, nextText);
    if (!diff) {
        return previousPayload;
    }

    const previousOffsets = buildOffsetMaps(previousText);
    const nextOffsets = buildOffsetMaps(nextText);
    const previousStartLine = lineInfoAt(previousOffsets, previousText.length, diff.start);
    const previousEndLine = lineInfoAt(previousOffsets, previousText.length, diff.previousEnd);
    const nextEndLine = lineInfoAt(nextOffsets, nextText.length, diff.nextEnd);
    const affectedPreviousStart = previousStartLine.lineStart;
    const affectedPreviousEnd = previousEndLine.lineEnd;
    const lineDelta = countNewlines(diff.insertedText) - countNewlines(diff.removedText);

    const remapRange = <T extends { startIndex: number; endIndex: number }>(range: T): T | null => {
        if (range.endIndex <= affectedPreviousStart) {
            return { ...range };
        }
        if (range.startIndex >= affectedPreviousEnd) {
            return {
                ...range,
                startIndex: range.startIndex + diff.delta,
                endIndex: range.endIndex + diff.delta,
            };
        }
        return null;
    };

    const tokens = (previousPayload.tokens || [])
        .map((token) => remapRange(token))
        .filter((token): token is EditorToken => Boolean(token))
        .sort((left, right) => left.startIndex - right.startIndex || left.endIndex - right.endIndex);

    const semanticHighlightTokens = (previousPayload.semanticHighlightTokens || [])
        .map((token) => remapRange(token))
        .filter((token): token is EditorToken => Boolean(token))
        .sort((left, right) => left.startIndex - right.startIndex || left.endIndex - right.endIndex);

    const diagnostics = (previousPayload.diagnostics || [])
        .map((diagnostic) => {
            const mapped = remapRange(diagnostic);
            if (!mapped || !diagnostic.secondary?.length) return mapped;
            const secondary: EditorDiagnosticLabel[] = [];
            for (const label of diagnostic.secondary) {
                if (!label.range) {
                    secondary.push(label);
                    continue;
                }
                const range = remapRange(label.range);
                // 宣言が編集された場合は再解析まで古い訂正案を表示しない。
                if (!range) return null;
                secondary.push({ ...label, range });
            }
            return { ...mapped, secondary };
        })
        .filter((diagnostic): diagnostic is EditorDiagnostic => Boolean(diagnostic))
        .sort((left, right) => left.startIndex - right.startIndex || left.endIndex - right.endIndex);

    const foldingRanges = (previousPayload.foldingRanges || [])
        .flatMap((range) => {
            if (range.endLine < previousStartLine.line) {
                return [{ ...range }];
            }
            if (range.startLine > previousEndLine.line) {
                return [{
                    ...range,
                    startLine: range.startLine + lineDelta,
                    endLine: range.endLine + lineDelta,
                }];
            }
            return [];
        })
        .sort((left, right) => left.startLine - right.startLine || left.endLine - right.endLine);

    const semanticTokens = (previousPayload.semanticTokens || [])
        .flatMap((token) => {
            const exprStart = remapIndex(token.exprSpan.start, affectedPreviousStart, affectedPreviousEnd, diff.delta);
            const exprEnd = remapIndex(token.exprSpan.end, affectedPreviousStart, affectedPreviousEnd, diff.delta);
            if (exprStart == null || exprEnd == null) {
                return [];
            }
            const argStart = token.argSpan ? remapIndex(token.argSpan.start, affectedPreviousStart, affectedPreviousEnd, diff.delta) : null;
            const argEnd = token.argSpan ? remapIndex(token.argSpan.end, affectedPreviousStart, affectedPreviousEnd, diff.delta) : null;
            return [{
                ...token,
                exprSpan: { start: exprStart, end: exprEnd },
                argSpan: argStart != null && argEnd != null ? { start: argStart, end: argEnd } : null,
            }];
        });

    const inlayHints = (previousPayload.inlayHints || [])
        .flatMap((hint) => {
            const position = remapIndex(hint.position, affectedPreviousStart, affectedPreviousEnd, diff.delta);
            const exprStart = remapIndex(hint.exprSpan.start, affectedPreviousStart, affectedPreviousEnd, diff.delta);
            const exprEnd = remapIndex(hint.exprSpan.end, affectedPreviousStart, affectedPreviousEnd, diff.delta);
            if (position == null || exprStart == null || exprEnd == null) {
                return [];
            }
            return [{
                ...hint,
                position,
                exprSpan: { start: exprStart, end: exprEnd },
            }];
        });

    return {
        ...previousPayload,
        tokens,
        semanticHighlightTokens,
        diagnostics,
        foldingRanges,
        semanticTokens,
        inlayHints,
    };
}

export function getTokenInsightFromAnalysis(text: string, snapshot: LanguageAnalysisSnapshot | null | undefined, index: number): TokenInsight | null {
    return tokenInsight(prepareAnalysis(text, snapshot), index);
}

function tokenInsight(prepared: PreparedLanguageAnalysis, index: number): TokenInsight | null {
    const hit = tokenAt(prepared, index);
    if (!hit) {
        return null;
    }

    const semantic = tokenSemanticAt(prepared, hit.tokenIndex);
    const resolution = tokenResolutionAt(prepared, hit.tokenIndex);
    const definition = resolvedDefinition(prepared, resolution);
    const candidates = definitionCandidates(prepared, resolution);
    const exprSpan = semantic?.expr_span ?? semantic?.expression_range ?? null;
    const argSpan = semantic?.arg_span ?? semantic?.arg_range ?? null;
    const exprRange = exprSpan ? rangeFromPrepared(prepared, exprSpan) : null;
    const argRange = argSpan ? rangeFromPrepared(prepared, argSpan) : null;

    return {
        tokenIndex: hit.tokenIndex,
        tokenKind: String(hit.token?.kind ?? ''),
        tokenSpan: { ...hit.span },
        inferredType: semantic?.inferred_type ?? null,
        exprSpan: exprRange,
        argIndex: Number.isInteger(semantic?.arg_index) ? Number(semantic?.arg_index) : null,
        argSpan: argRange,
        resolvedDefId: resolution?.resolved_def_id != null ? Number(resolution.resolved_def_id) : null,
        candidateDefIds: analysisArray(resolution?.candidate_def_ids).map((value) => Number(value)),
        definitionCandidates: candidates,
        resolvedDefinition: definition
            ? {
                id: definition.id,
                name: definition.name,
                kind: definition.kind,
                span: definition.span ?? null,
                filePath: spanFilePath(definition.span),
            }
            : null,
    };
}

function formatRange(span?: { start?: number; end?: number } | null): string | null {
    if (!span) {
        return null;
    }
    return `[${Number(span.start ?? 0)}, ${Number(span.end ?? 0)})`;
}

function formatHoverExpression(text: string, span?: { start?: number; end?: number } | null): string | null {
    if (!span) {
        return null;
    }
    const start = Math.max(0, Math.min(text.length, Math.trunc(Number(span.start ?? 0))));
    const end = Math.max(start, Math.min(text.length, Math.trunc(Number(span.end ?? start))));
    const snippet = text.slice(start, end).replace(/\s+/g, ' ').trim();
    if (!snippet) {
        return null;
    }
    if (snippet.length <= 160) {
        return snippet;
    }
    return `${snippet.slice(0, 157)}...`;
}

function resolveHoverExpressionSpan(prepared: PreparedLanguageAnalysis, insight: TokenInsight): { start: number; end: number } | null {
    const semanticStart = Number(insight.exprSpan?.start);
    const semanticEnd = Number(insight.exprSpan?.end);
    const semanticSpan = Number.isFinite(semanticStart) && Number.isFinite(semanticEnd) && semanticEnd > semanticStart
        ? { start: semanticStart, end: semanticEnd }
        : null;
    const astSpan = expressionSpanFromAst(prepared, insight.tokenSpan);
    if (!semanticSpan) {
        return astSpan;
    }
    if (!astSpan) {
        return semanticSpan;
    }
    if (astSpan.start === semanticSpan.start && astSpan.end > semanticSpan.end) {
        return astSpan;
    }
    if (semanticSpan.start === insight.tokenSpan.startIndex && semanticSpan.end <= insight.tokenSpan.endIndex) {
        return astSpan;
    }
    return semanticSpan;
}

function definitionLocationFromSpan(prepared: PreparedLanguageAnalysis, source?: AnalysisSpan | null): DefinitionLocation | null {
    if (!source) {
        return null;
    }
    const targetPath = spanFilePath(source);
    if (spanBelongsToActivePath(prepared, source)) {
        const span = spanFromPrepared(prepared, source);
        if (!span) {
            return null;
        }
        return {
            targetIndex: span.startIndex,
            targetPath: targetPath ?? prepared.activePath,
            targetRange: {
                startIndex: span.startIndex,
                endIndex: span.endIndex,
            },
            targetByteRange: rawByteRangeFromSpan(source),
            targetSpan: source,
            isCrossFile: false,
        };
    }
    const byteRange = rawByteRangeFromSpan(source);
    return {
        targetIndex: 0,
        targetPath,
        targetRange: null,
        targetByteRange: byteRange,
        targetSpan: source,
        isCrossFile: true,
    };
}

export function mapAnalysisSpanToTextRange(text: string, source?: AnalysisSpan | null, activePath?: string | null): AnalysisTextRange | null {
    const prepared = prepareAnalysis(text, {
        activePath: normalizeAnalysisPath(activePath) ?? spanFilePath(source),
    });
    const span = spanFromPrepared(prepared, source);
    if (!span || span.endIndex < span.startIndex) {
        return null;
    }
    return {
        startIndex: span.startIndex,
        endIndex: span.endIndex,
    };
}

export function getHoverInfoFromAnalysis(text: string, snapshot: LanguageAnalysisSnapshot | null | undefined, index: number): HoverInfo | null {
    return hoverInfo(prepareAnalysis(text, snapshot), index);
}

function hoverInfo(prepared: PreparedLanguageAnalysis, index: number): HoverInfo | null {
    const insight = tokenInsight(prepared, index);
    if (!insight) {
        return null;
    }

    const lines: string[] = [];
    const expressionSpan = resolveHoverExpressionSpan(prepared, insight);
    const expression = formatHoverExpression(prepared.text, expressionSpan);
    if (expression) {
        lines.push(`expr: ${expression}`);
    }
    if (insight.inferredType) {
        lines.push(`type: ${insight.inferredType}`);
    }
    if (Number.isInteger(insight.argIndex)) {
        const argRange = formatRange(insight.argSpan);
        lines.push(`arg#${insight.argIndex}: ${argRange ?? '[0, 0)'}`);
    }
    if (insight.resolvedDefinition) {
        lines.push(`def: ${insight.resolvedDefinition.kind ?? ''} ${insight.resolvedDefinition.name ?? ''}`.trim());
    }
    if (insight.definitionCandidates.length > 1) {
        lines.push(`candidates: ${insight.definitionCandidates.map((item) => `${item.id}:${item.name}`).join(', ')}`);
    }
    if (lines.length === 0) {
        return null;
    }

    return {
        content: lines.join('\n'),
        startIndex: insight.tokenSpan.startIndex,
        endIndex: insight.tokenSpan.endIndex,
    };
}

export function getDefinitionLocationFromAnalysis(text: string, snapshot: LanguageAnalysisSnapshot | null | undefined, index: number): DefinitionLocation | null {
    return definitionLocation(prepareAnalysis(text, snapshot), index);
}

function definitionLocation(prepared: PreparedLanguageAnalysis, index: number): DefinitionLocation | null {
    const hit = tokenAt(prepared, index);
    if (!hit) return null;
    const resolution = tokenResolutionAt(prepared, hit.tokenIndex);
    const definition = resolvedDefinition(prepared, resolution);
    return definitionLocationFromSpan(prepared, definition?.span);
}

export function getOccurrencesFromAnalysis(text: string, snapshot: LanguageAnalysisSnapshot | null | undefined, index: number): Occurrence[] {
    return occurrences(prepareAnalysis(text, snapshot), index);
}

function occurrences(prepared: PreparedLanguageAnalysis, index: number): Occurrence[] {
    const hit = tokenAt(prepared, index);
    if (!hit) return [];
    const resolution = tokenResolutionAt(prepared, hit.tokenIndex);
    if (!resolution) return [];
    prepared.occurrences ??= indexReferences(analysisArray(prepared.snapshot.resolve?.references),
        prepared.resolutionByIndex.values(), span => spanFromPrepared(prepared, span));
    return prepared.occurrences(resolution.resolved_def_id ?? null, resolution.name);
}

// 版が確定した解析結果だけを共有する。単発の公開 API は渡された内容を
// 毎回読み、同じ名前や本文を持つ別ファイルの参照先を引き継がない。
export function createAnalysisQueries(text: string, snapshot: LanguageAnalysisSnapshot) {
    const prepared = prepareAnalysis(text, snapshot);
    return {
        getTokenInsight: (index: number) => tokenInsight(prepared, index),
        getHoverInfo: (index: number) => hoverInfo(prepared, index),
        getDefinitionLocation: (index: number) => definitionLocation(prepared, index),
        getOccurrences: (index: number) => occurrences(prepared, index),
        setParse(parse: LanguageAnalysisSnapshot['parse']) {
            if (prepared.snapshot.parse === parse) return;
            prepared.snapshot = { ...prepared.snapshot, parse };
            prepared.expressionAt = undefined;
        },
    };
}

const bridge = {
    createAnalysisQueries,
    foldingRangesFromParse,
    previewTokens,
    overlayTokens,
    buildEditorUpdatePayloadFromAnalysis,
    remapEditorUpdatePayloadForTextChange,
    getTokenInsightFromAnalysis,
    getHoverInfoFromAnalysis,
    getDefinitionLocationFromAnalysis,
    mapAnalysisSpanToTextRange,
    getOccurrencesFromAnalysis,
};

if (typeof window !== 'undefined') {
    window.NEPLPlaygroundLanguageAnalysis = bridge;
}

export { bridge as NEPLPlaygroundLanguageAnalysis };

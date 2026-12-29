// nodesrc/parser.ts
// 目的:
// - .n.md（拡張 Markdown）から doctest と本文を抽出する
// - .nepl 内のドキュメントコメント（//: と ///）から doctest と本文を抽出する
// - HTML 生成向けに、.n.md を AST（見出しネスト / ルビ / Gloss / リンク / コードフェンス /
//   table / strong / em / strike / blockquote / ordered list 等）へ変換する
//
// 方針:
// - doctest は「neplg2:test」行の直後の ```neplg2 コードブロックを 1 テストケースとして扱う
// - コードブロック内の行頭 "|" は「本文では隠したい前置き」だが、テスト実行には含める
// - 外部ライブラリを使用しない

import * as fs from "node:fs";
import * as path from "node:path";

// ===== Inline Node Types =====

export type InlineNode =
  | { type: "text"; text: string }
  | { type: "code_inline"; text: string }
  | { type: "math"; display: boolean; text: string }
  | { type: "strong"; children: InlineNode[] }
  | { type: "em"; children: InlineNode[] }
  | { type: "strike"; children: InlineNode[] }
  | { type: "ruby"; base: InlineNode[]; ruby: InlineNode[] }
  | { type: "gloss"; base: InlineNode[]; notes: InlineNode[][] }
  | { type: "link"; text: InlineNode[]; href: string }
  | { type: "image"; alt: string; src: string };

export type TableAlign = null | "left" | "center" | "right";

// ===== Block Node Types =====

export type SectionNode = {
  type: "section";
  level: number;
  heading: InlineNode[];
  children: BlockNode[];
  kind?: string;
  typeInfo?: string;
};

export type BlockNode =
  | { type: "document"; children: BlockNode[] }
  | SectionNode
  | { type: "paragraph"; inlines: InlineNode[] }
  | { type: "hr" }
  | { type: "list"; ordered: boolean; items: InlineNode[][] }
  | { type: "code"; lang: string; text: string }
  | { type: "table"; align: TableAlign[]; head: InlineNode[][]; rows: InlineNode[][][] }
  | { type: "blockquote"; children: BlockNode[] };

// ===== Doctest Types =====

interface DiagSpan {
  file: string | null;
  line: number;
  col: number;
}

interface Doctest {
  example?: { id: string; source: string; title: string };
  origin?: { file: string; index: number };
  tags: string[];
  code: string;
  hiddenMap: boolean[];
  stdin: string | null;
  argv: unknown;
  stdout: string | null;
  stderr: string | null;
  ret: unknown;
  exit_code: unknown;
  diag_codes: string[];
  diag_spans: DiagSpan[];
}

// ===== Doctest Utilities =====

const doctestDirective = /^\s*neplg2:test(?:\[([^\]]+)\])?\s*$/;

function stripHiddenPrefix(line: string): string {
  if (line.startsWith("|")) {
    const t = line.slice(1);
    return t.startsWith(" ") ? t.slice(1) : t;
  }
  return line;
}

function parseMetaValue(raw: unknown): unknown {
  const s = String(raw ?? "").trim();
  if (!s) return "";
  if (s.startsWith('"') || s.startsWith("'") || s.startsWith("[") || s.startsWith("{")) {
    try {
      if (s.startsWith("'")) {
        const body = s.slice(1, s.endsWith("'") ? -1 : undefined);
        return body
          .replace(/\\'/g, "'")
          .replace(/\\\\/g, "\\")
          .replace(/\\n/g, "\n")
          .replace(/\\r/g, "\r")
          .replace(/\\t/g, "\t");
      }
      return JSON.parse(s);
    } catch {
      return s;
    }
  }
  return s;
}

function parseRetValue(raw: unknown): unknown {
  const parsed = parseMetaValue(raw);
  if (typeof parsed === "number") return parsed;
  if (typeof parsed !== "string") return parsed;
  const s = parsed.trim();
  if (/^-?\d+$/.test(s)) return parseInt(s, 10);
  if (/^-?(?:\d+\.\d*|\d*\.\d+)$/.test(s)) return parseFloat(s);
  return parsed;
}

function parseDiagSpanEntry(raw: unknown): DiagSpan | null {
  if (raw && typeof raw === "object" && !Array.isArray(raw)) {
    const r = raw as Record<string, unknown>;
    const line = Number(r.line);
    const col = Number(r.col);
    if (!Number.isFinite(line) || !Number.isFinite(col)) return null;
    const fileRaw = r.file;
    return {
      file: fileRaw === undefined || fileRaw === null ? null : String(fileRaw).trim(),
      line,
      col,
    };
  }
  const s = String(raw ?? "").trim();
  if (!s) return null;
  let m = s.match(/^(\d+)\s*:\s*(\d+)$/);
  if (m) return { file: null, line: parseInt(m[1], 10), col: parseInt(m[2], 10) };
  m = s.match(/^(.+):(\d+):(\d+)$/);
  if (m) return { file: String(m[1]).trim(), line: parseInt(m[2], 10), col: parseInt(m[3], 10) };
  return null;
}

function parseDiagSpanList(parsed: unknown): DiagSpan[] {
  const vals: unknown[] = Array.isArray(parsed)
    ? parsed
    : String(parsed).split(",").map(x => x.trim()).filter(Boolean);
  return vals.map(v => parseDiagSpanEntry(v)).filter((x): x is DiagSpan => x !== null);
}

function parseMlstrMeta(lines: string[], start: number, opts: ScanOptions): { value: string; nextIndex: number } {
  const parts: string[] = [];
  let j = start;
  while (j < lines.length) {
    const line = opts.lineTransform(lines[j]);
    const m = line.match(/^\s*##:\s?(.*)$/);
    if (!m) break;
    parts.push(m[1]);
    j++;
  }
  return {
    value: parts.length > 0 ? parts.join("\n") + "\n" : "",
    nextIndex: j,
  };
}

// ===== Doctest Scanner =====

const exampleName = /^[a-z][a-z0-9]*(?:_[a-z0-9]+)*$/;

function updateFence(fence: string, line: string): string {
  const match = line.trimStart().match(/^(`{3,}|~{3,})(.*)$/);
  if (!match) return fence;
  if (!fence) return match[1];
  return match[1].startsWith(fence) && !match[2].trim() ? "" : fence;
}

interface ScanOptions {
  lineTransform: (raw: string) => string;
  isHiddenLine: (raw: string) => boolean;
  isDocLine?: (raw: string) => boolean;
  fallbackCode?: string | null;
}

const markdownScan: ScanOptions = {
  lineTransform: raw => raw,
  isHiddenLine: raw => raw.startsWith("|"),
};

// 引数の配列や複数行の入出力は、テスト実行時と文書表示時に同じ規則で読む。
// 同じ診断項目を複数指定できるため、各項目を出現順に保持する。
function readDoctestMeta(lines: string[], start: number, opts: ScanOptions, ids?: Set<string>) {
  const match = doctestDirective.exec(opts.lineTransform(lines[start]));
  if (!match) return null;
  const tags = (match[1] ?? "").split(",").map(s => s.trim()).filter(Boolean);
  const rows: { key: string; value: unknown }[] = [];
  let caseId: string | undefined;
  let i = start + 1;
  while (i < lines.length) {
    const raw = lines[i];
    const line = opts.lineTransform(raw);
    if (doctestDirective.test(line) || /^\s*```\s*neplg2\s*$/.test(line)) break;
    if (opts.isDocLine && !opts.isDocLine(raw)) break;
    const field = line.match(
      /^\s*(case|stdin|argv|stdout|stderr|ret|exit_code|diag_code|diag_codes|diag_span|diag_spans)\s*:\s*(.*?)\s*$/,
    );
    i++;
    if (!field) continue;
    const [, key, rawValue] = field;
    if (key === "case") {
      if (caseId || !exampleName.test(rawValue) || ids?.has(rawValue)) {
        throw new Error("invalid or duplicate doctest case at line " + i + ": " + rawValue);
      }
      ids?.add(rawValue);
      caseId = rawValue;
    } else if ((key === "stdin" || key === "stdout" || key === "stderr") && rawValue === "mlstr:") {
      const parsed = parseMlstrMeta(lines, i, opts);
      rows.push({ key, value: parsed.value });
      i = parsed.nextIndex;
    } else {
      const value = key === "ret" || key === "exit_code" ? parseRetValue(rawValue) : parseMetaValue(rawValue);
      rows.push({ key, value });
    }
  }
  return { caseId, tags, rows, nextIndex: i };
}

export function parseDoctestMeta(text: string) {
  return readDoctestMeta(text.split(/\r?\n/), 0, markdownScan);
}

function scanForDoctests(lines: string[], opts: ScanOptions): Doctest[] {
  const doctests: Doctest[] = [];
  const ids = new Set<string>();
  let title = "";
  let fence = "";

  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i];
    const line = opts.lineTransform(raw);

    fence = updateFence(fence, line);
    if (fence) continue;
    const heading = line.match(/^\s*#{1,6}\s+(.+?)\s*$/);
    if (heading) title = heading[1];
    const header = readDoctestMeta(lines, i, opts, ids);
    if (!header) continue;
    const { caseId, tags, rows } = header;
    const meta: Omit<Doctest, "tags" | "code" | "hiddenMap" | "example" | "origin"> = {
      stdin: null,
      argv: null,
      stdout: null,
      stderr: null,
      ret: null,
      exit_code: null,
      diag_codes: [],
      diag_spans: [],
    };
    for (const { key, value } of rows) {
      if (key === "diag_code" || key === "diag_codes") {
        const codes = key === "diag_code" ? [value] : Array.isArray(value) ? value : String(value).split(",");
        for (const entry of codes) {
          const code = String(entry).trim();
          if (code) meta.diag_codes.push(code);
        }
      } else if (key === "diag_span") {
        const span = parseDiagSpanEntry(value);
        if (span) meta.diag_spans.push(span);
      } else if (key === "diag_spans") {
        meta.diag_spans.push(...parseDiagSpanList(value));
      } else if (key === "ret" || key === "exit_code" || key === "argv") {
        meta[key] = value;
      } else if (key === "stdin" || key === "stdout" || key === "stderr") {
        meta[key] = value as string | null;
      }
    }
    let j = header.nextIndex;
    const hasFence = j < lines.length && /^\s*```\s*neplg2\s*$/.test(opts.lineTransform(lines[j]));
    if (!hasFence) {
      if (caseId) throw new Error("missing code fence for doctest case " + caseId);
      if (typeof opts.fallbackCode === "string") {
        const fallbackCode = opts.fallbackCode.endsWith("\n") ? opts.fallbackCode : opts.fallbackCode + "\n";
        const fallbackHiddenMap = fallbackCode.replace(/\r\n/g, "\n").split("\n").slice(0, -1).map(() => false);
        doctests.push({
          tags,
          code: fallbackCode,
          hiddenMap: fallbackHiddenMap,
          ...meta,
        });
        i = j - 1;
      }
      continue;
    }

    j++;
    const codeLines: string[] = [];
    const hiddenMap: boolean[] = [];
    while (j < lines.length) {
      const r3 = lines[j];
      const l3 = opts.lineTransform(r3);
      if (/^\s*```\s*$/.test(l3)) break;
      const hidden = opts.isHiddenLine(r3);
      const plain = stripHiddenPrefix(l3);
      codeLines.push(plain);
      hiddenMap.push(hidden);
      j++;
    }

    if (caseId && (j >= lines.length || !codeLines.join("").trim())) {
      throw new Error("unclosed or empty code fence for doctest case " + caseId);
    }
    doctests.push({
      ...(caseId ? { example: {
        id: caseId,
        source: lines.slice(i, j + 1).map(opts.lineTransform).join("\n"),
        title: title || caseId,
      } } : {}),
      tags,
      code: codeLines.join("\n") + "\n",
      hiddenMap,
      ...meta,
    });

    i = j;
  }

  return doctests;
}

// ===== .n.md / .nepl Parsers =====

function parseNmdText(text: string): { doctests: Doctest[] } {
  const lines = text.replace(/\r\n/g, "\n").split("\n");
  const doctests = scanForDoctests(lines, markdownScan);
  return { doctests };
}

interface NeplDocBlock {
  sourceLines: string[];
  declaration: number | null;
  name?: string;
  kind?: string;
  typeInfo?: string;
}

const { collectNeplDocumentation, neplDocLine, renderNeplDocBlock } = require("./nepl_documentation") as {
  collectNeplDocumentation(lines: string[]): NeplDocBlock[];
  neplDocLine(raw: string): string | null;
  renderNeplDocBlock(block: NeplDocBlock): string[];
};

type ExampleIndex = Map<string, { test: Doctest; index: number }>;

function indexExamples(tests: Doctest[]): ExampleIndex {
  const named: ExampleIndex = new Map();
  tests.forEach((test, i) => {
    if (!test.example) return;
    const id = test.example.id;
    if (named.has(id)) throw new Error("duplicate doctest case " + id);
    named.set(id, { test, index: i + 1 });
  });
  return named;
}

// 参照先は同じ文書内、またはリポジトリ内の文書テストに限定する。
// テスト結果の識別子には、参照先でのファイル名と通し番号を使用する。
function externalExampleFile(file: string): string {
  if (!/^tests\/(?:[a-zA-Z0-9_-]+\/)*[a-zA-Z0-9_-]+\.n\.md$/.test(file)) {
    throw new Error("invalid doctest path " + file);
  }
  const root = fs.realpathSync(path.join(__dirname, "..", "tests"));
  const target = fs.realpathSync(path.join(__dirname, "..", file));
  const relative = path.relative(root, target);
  if (path.isAbsolute(relative) || relative.split(path.sep)[0] === "..") {
    throw new Error("doctest is outside the tests directory: " + file);
  }
  return target;
}

function hasExpectation(test: Doctest): boolean {
  if (test.tags.includes("compile_fail")) return test.diag_codes.length > 0;
  return test.tags.includes("should_panic") || test.ret != null || test.exit_code != null ||
    test.stdout != null || test.stderr != null;
}

function parseNeplDocumentation(text: string, blocks: NeplDocBlock[]) {
  const registered = new Set<NeplDocBlock>();
  const runnable = new Set<NeplDocBlock>();
  const doctests: Doctest[] = [];
  for (const block of blocks) {
    const tests = scanForDoctests(block.sourceLines, {
      lineTransform: raw => neplDocLine(raw) ?? "",
      isHiddenLine: raw => /^\s*\/\/(?::|\/)\|/.test(raw),
      isDocLine: raw => neplDocLine(raw) !== null,
      fallbackCode: text,
    });
    if (tests.length) registered.add(block);
    if (tests.some(test => !test.tags.includes("skip") && hasExpectation(test))) runnable.add(block);
    doctests.push(...tests);
  }

  const local = indexExamples(doctests);
  const files = new Map<string, { file: string; cases: ExampleIndex }>();
  const selected = new Map<string, Doctest>();
  const lines: string[] = [];
  for (const block of blocks) {
    let fence = "";
    for (const line of renderNeplDocBlock(block)) {
      fence = updateFence(fence, line);
      if (fence || !/^\s*neplg2:example\b/.test(line)) {
        lines.push(line);
        continue;
      }
      const match = line.match(/^\s*neplg2:example\s+([^#\s]*)#(\S+)\s*$/);
      if (!match || !exampleName.test(match[2])) throw new Error("invalid doctest reference " + line);
      const [, external, id] = match;
      let catalog = files.get(external);
      if (external && !catalog) {
        const file = externalExampleFile(external);
        catalog = { file, cases: indexExamples(parseNmdText(fs.readFileSync(file, "utf-8")).doctests) };
        files.set(external, catalog);
      }
      const found = (catalog?.cases ?? local).get(id);
      if (!found) throw new Error("unknown doctest case " + external + "#" + id);
      const { test, index } = found;
      if (test.tags.includes("skip") || !hasExpectation(test)) {
        throw new Error("referenced doctest must run and check its result: " + id);
      }
      if (catalog) {
        if (local.has(id) || (selected.has(id) && selected.get(id) !== test)) {
          throw new Error("ambiguous doctest case " + id);
        }
        if (!selected.has(id)) {
          selected.set(id, test);
          doctests.push({ ...test, origin: { file: catalog.file, index } });
        }
      }
      registered.add(block);
      runnable.add(block);
      lines.push("", "[実行例](#example-" + id + ")", "");
    }
  }
  if (selected.size) lines.push("", "# 実行例");
  for (const { example } of selected.values()) {
    if (example) lines.push("", "## " + example.title, "", example.source, "");
  }
  return { doctests, docText: lines.join("\n") + "\n", registered, runnable };
}

function parseNeplText(text: string): { doctests: Doctest[]; docText: string } {
  const blocks = collectNeplDocumentation(text.replace(/\r\n/g, "\n").split("\n"));
  const { doctests, docText } = parseNeplDocumentation(text, blocks);
  return { doctests, docText };
}

// ===== Inline Parser =====

function normalizeNewlinesLiteral(s: string): string {
  return s.replace(/\\n/g, "\n");
}

function splitGlossParts(inner: string): string[] {
  const parts: string[] = [];
  let buf = "";
  let bracket = 0;
  for (let k = 0; k < inner.length; k++) {
    const ch = inner[k];
    if (ch === "[") bracket++;
    if (ch === "]") bracket = Math.max(0, bracket - 1);
    if (ch === "/" && bracket === 0) {
      parts.push(buf);
      buf = "";
      continue;
    }
    buf += ch;
  }
  parts.push(buf);
  return parts;
}

// 区切りの直前にあるバックスラッシュだけをエスケープとして解釈する。
function bracketEscape(s: string, start: number): { end: number; text: string } {
  let end = start + 1;
  while (s[end] === "\\") end++;
  if (end === s.length || !"[]/".includes(s[end])) {
    return { end, text: s.slice(start, end) };
  }
  const count = end - start;
  const escaped = count % 2;
  return {
    end: end + escaped,
    text: "\\".repeat(Math.floor(count / 2)) + (escaped ? s[end] : ""),
  };
}

function linkTargetEnd(s: string, open: number): number {
  if (s[open] !== "(") return -1;
  let depth = 1;
  for (let i = open + 1; i < s.length; i++) {
    if (s[i] === "\\") i++;
    else if (s[i] === "(") depth++;
    else if (s[i] === ")" && --depth === 0) return i;
  }
  return -1;
}

type BracketRange = { close: number; slash: number; targetEnd: number };

// リンクのラベルにはルビや角括弧を含められる。各段の区切りは同じ深さで対応させる。
function inlineBracketRanges(s: string): Map<number, BracketRange> {
  const ranges = new Map<number, BracketRange>();
  const stack: { start: number; slash: number; containsLink: boolean }[] = [];
  for (let i = 0; i < s.length; i++) {
    if (s[i] === "\\") {
      i = bracketEscape(s, i).end - 1;
      continue;
    }
    if (s[i] === "`" || s[i] === "$") {
      const delimiter = s.startsWith("$$", i) ? "$$" : s[i];
      const end = s.indexOf(delimiter, i + delimiter.length);
      if (end >= 0) i = end + delimiter.length - 1;
      continue;
    }
    if (s[i] === "[") {
      stack.push({ start: i, slash: -1, containsLink: false });
      continue;
    }
    const label = stack[stack.length - 1];
    if (!label) continue;
    if (s[i] === "/" && label.slash < 0) label.slash = i;
    if (s[i] !== "]") continue;
    stack.pop();

    const targetEnd = linkTargetEnd(s, i + 1);
    // アンカーを入れ子にせず、内側のリンクとその前後の文字を保持する。
    if (!label.containsLink) {
      ranges.set(label.start, { close: i, slash: label.slash, targetEnd });
    }
    const parent = stack[stack.length - 1];
    if (parent && (label.containsLink || (targetEnd >= 0 && s[label.start - 1] !== "!"))) {
      parent.containsLink = true;
    }
    if (targetEnd >= 0) i = targetEnd;
  }
  return ranges;
}

export function parseInlines(text: string): InlineNode[] {
  const s = normalizeNewlinesLiteral(text);
  const brackets = s.includes("[") ? inlineBracketRanges(s) : null;
  const out: InlineNode[] = [];
  let i = 0;

  const pushText = (t: string): void => {
    if (!t) return;
    const prev = out[out.length - 1];
    if (prev && prev.type === "text") prev.text += t;
    else out.push({ type: "text", text: t });
  };

  // Find closing delimiter starting from `from`.
  // If skipDouble is given, skip that longer sequence at matches of `close`.
  const findClose = (from: number, close: string, skipDouble?: string): number => {
    let j = from;
    while (j <= s.length - close.length) {
      if (s.startsWith(close, j)) {
        if (skipDouble && s.startsWith(skipDouble, j)) {
          j += skipDouble.length;
          continue;
        }
        return j;
      }
      j++;
    }
    return -1;
  };

  while (i < s.length) {
    if (s[i] === "\\") {
      const escaped = bracketEscape(s, i);
      pushText(escaped.text);
      i = escaped.end;
      continue;
    }

    // $$...$$ (must check before $)
    if (s.startsWith("$$", i)) {
      const end = findClose(i + 2, "$$");
      if (end >= 0) {
        out.push({ type: "math", display: true, text: s.slice(i + 2, end) });
        i = end + 2;
        continue;
      }
    }

    // $...$
    if (s[i] === "$") {
      const end = findClose(i + 1, "$");
      if (end >= 0) {
        out.push({ type: "math", display: false, text: s.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
    }

    // `...`
    if (s[i] === "`") {
      const end = findClose(i + 1, "`");
      if (end >= 0) {
        out.push({ type: "code_inline", text: s.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
    }

    // ~~...~~
    if (s.startsWith("~~", i)) {
      const end = findClose(i + 2, "~~");
      if (end >= 0) {
        out.push({ type: "strike", children: parseInlines(s.slice(i + 2, end)) });
        i = end + 2;
        continue;
      }
    }

    // **...** (must check before *)
    if (s.startsWith("**", i)) {
      const end = findClose(i + 2, "**");
      if (end >= 0) {
        out.push({ type: "strong", children: parseInlines(s.slice(i + 2, end)) });
        i = end + 2;
        continue;
      }
    }

    // *...* (not **)
    if (s[i] === "*" && !s.startsWith("**", i)) {
      const end = findClose(i + 1, "*", "**");
      if (end >= 0) {
        out.push({ type: "em", children: parseInlines(s.slice(i + 1, end)) });
        i = end + 1;
        continue;
      }
    }

    // {.../...} gloss
    if (s[i] === "{") {
      const closeIdx = findClose(i + 1, "}");
      if (closeIdx >= 0) {
        const inner = s.slice(i + 1, closeIdx);
        const parts = splitGlossParts(inner).map(p => p.trim());
        if (parts.length >= 2) {
          out.push({
            type: "gloss",
            base: parseInlines(parts[0]),
            notes: parts.slice(1).map(p => parseInlines(p)),
          });
          i = closeIdx + 1;
          continue;
        }
      }
    }

    // ![alt](src) image (must check before link)
    if (s.startsWith("![", i)) {
      const label = brackets?.get(i + 1);
      if (label && label.targetEnd >= 0) {
        out.push({ type: "image", alt: s.slice(i + 2, label.close), src: s.slice(label.close + 2, label.targetEnd) });
        i = label.targetEnd + 1;
        continue;
      }
    }

    // [text](url) link or [text/ruby] ruby
    if (s[i] === "[") {
      const label = brackets?.get(i);
      if (label && label.targetEnd >= 0) {
        out.push({
          type: "link",
          text: parseInlines(s.slice(i + 1, label.close)),
          href: s.slice(label.close + 2, label.targetEnd),
        });
        i = label.targetEnd + 1;
        continue;
      }
      if (label && label.slash >= 0) {
        out.push({
          type: "ruby",
          base: parseInlines(s.slice(i + 1, label.slash)),
          ruby: parseInlines(s.slice(label.slash + 1, label.close)),
        });
        i = label.close + 1;
        continue;
      }
    }

    pushText(s[i]);
    i++;
  }

  return out;
}

// ===== Block Parse Helpers =====

function isHeadingLine(line: string): { level: number; text: string; kind: string | null; type: string | null } | null {
  const m = /^(#{1,6})\s+(.*?)(?:\s+\{(.*)\})?\s*$/.exec(line);
  if (!m) return null;
  const level = m[1].length;
  const text = m[2];
  const attrStr = m[3] ?? "";
  let kind: string | null = null;
  let type: string | null = null;
  if (attrStr) {
    const kindMatch = attrStr.match(/kind=([^\s]+)/);
    if (kindMatch) kind = kindMatch[1];
    const typeMatch = attrStr.match(/type=(<.*>)/);
    if (typeMatch) type = typeMatch[1];
  }
  return { level, text, kind, type };
}

function isFenceStart(line: string): { lang: string } | null {
  const m = /^```([^\s`]*)\s*$/.exec(line);
  if (!m) return null;
  return { lang: m[1] ?? "" };
}

function isFenceEnd(line: string): boolean {
  return /^```\s*$/.test(line);
}

function isBreakHrClose1(line: string): boolean {
  return line === "---";
}

function isBreakClose1(line: string): boolean {
  return line === ";;;";
}

function isHrOnly(line: string): boolean {
  return /^-{4,}\s*$/.test(line);
}

// ===== Table Parsing =====

function parseTableCells(line: string): string[] {
  const trimmed = line.trim();
  const inner = trimmed.startsWith("|") ? trimmed.slice(1) : trimmed;
  const withoutTrail = inner.endsWith("|") ? inner.slice(0, -1) : inner;
  return withoutTrail.split("|").map(c => c.trim());
}

function isTableLine(line: string): boolean {
  return line.trim().startsWith("|");
}

function isTableSeparatorLine(line: string): boolean {
  const cells = parseTableCells(line);
  return cells.length > 0 && cells.every(c => /^:?-+:?$/.test(c.trim()));
}

function parseTableAlign(sepLine: string): TableAlign[] {
  return parseTableCells(sepLine).map(cell => {
    if (/^:[-]+:$/.test(cell)) return "center";
    if (/^:[-]+$/.test(cell)) return "left";
    if (/^[-]+:$/.test(cell)) return "right";
    return null;
  });
}

// ===== Block AST Builder =====

type ContainerNode = { children: BlockNode[] };

function parseNmdAstFromLines(lines: string[]): BlockNode[] {
  const rootChildren: BlockNode[] = [];

  type StackEntry = { level: number; node: ContainerNode };
  const stack: StackEntry[] = [{ level: 0, node: { children: rootChildren } }];

  const curContainer = (): ContainerNode => stack[stack.length - 1].node;

  const closeToLevel = (level: number): void => {
    while (stack.length > 1 && stack[stack.length - 1].level >= level) {
      stack.pop();
    }
  };

  const closeOne = (): void => {
    if (stack.length > 1) stack.pop();
  };

  // Test if a line breaks out of a paragraph
  const isBlockStarter = (ln: string, nextLn?: string): boolean => {
    if (ln.trim() === "") return true;
    if (isFenceStart(ln)) return true;
    if (isHeadingLine(ln)) return true;
    if (isBreakHrClose1(ln)) return true;
    if (isBreakClose1(ln)) return true;
    if (isHrOnly(ln)) return true;
    if (ln.startsWith(">")) return true;
    if (/^[-*]\s/.test(ln)) return true;
    if (/^\d+\.\s/.test(ln)) return true;
    if (isTableLine(ln) && nextLn !== undefined && isTableSeparatorLine(nextLn)) return true;
    return false;
  };

  let i = 0;
  while (i < lines.length) {
    const line = lines[i];

    // Code fence
    const fs0 = isFenceStart(line);
    if (fs0) {
      let j = i + 1;
      const codeLines: string[] = [];
      while (j < lines.length && !isFenceEnd(lines[j])) {
        codeLines.push(lines[j]);
        j++;
      }
      if (j < lines.length && isFenceEnd(lines[j])) j++;
      curContainer().children.push({ type: "code", lang: fs0.lang, text: codeLines.join("\n") });
      i = j;
      continue;
    }

    // Heading
    const h = isHeadingLine(line);
    if (h) {
      closeToLevel(h.level);
      const sec: BlockNode = {
        type: "section",
        level: h.level,
        heading: parseInlines(h.text),
        children: [],
        ...(h.kind ? { kind: h.kind } : {}),
        ...(h.type ? { typeInfo: h.type } : {}),
      };
      curContainer().children.push(sec);
      stack.push({ level: h.level, node: sec as unknown as ContainerNode });
      i++;
      continue;
    }

    // Breaks / Hr
    if (isBreakHrClose1(line)) {
      curContainer().children.push({ type: "hr" });
      closeOne();
      i++;
      continue;
    }
    if (isBreakClose1(line)) {
      closeOne();
      i++;
      continue;
    }
    if (isHrOnly(line)) {
      curContainer().children.push({ type: "hr" });
      i++;
      continue;
    }

    // Blank
    if (line.trim() === "") {
      i++;
      continue;
    }

    // Blockquote
    if (line.startsWith(">")) {
      const bqLines: string[] = [];
      let j = i;
      while (j < lines.length) {
        const ln = lines[j];
        if (ln.startsWith(">")) {
          bqLines.push(ln.replace(/^>\s?/, ""));
          j++;
        } else if (ln.trim() === "" && j > i && j + 1 < lines.length && lines[j + 1].startsWith(">")) {
          // blank line between blockquote paragraphs
          bqLines.push("");
          j++;
        } else {
          break;
        }
      }
      // Remove trailing blank lines
      while (bqLines.length > 0 && bqLines[bqLines.length - 1].trim() === "") bqLines.pop();
      const bqChildren = parseNmdAstFromLines(bqLines);
      curContainer().children.push({ type: "blockquote", children: bqChildren });
      i = j;
      continue;
    }

    // Table
    if (isTableLine(line) && i + 1 < lines.length && isTableSeparatorLine(lines[i + 1])) {
      const headCells = parseTableCells(line).map(c => parseInlines(c));
      const align = parseTableAlign(lines[i + 1]);
      const rows: InlineNode[][][] = [];
      let j = i + 2;
      while (j < lines.length && isTableLine(lines[j]) && !isTableSeparatorLine(lines[j])) {
        rows.push(parseTableCells(lines[j]).map(c => parseInlines(c)));
        j++;
      }
      curContainer().children.push({ type: "table", align, head: headCells, rows });
      i = j;
      continue;
    }

    // Ordered list
    if (/^\d+\.\s/.test(line)) {
      const items: InlineNode[][] = [];
      let j = i;
      while (j < lines.length && /^\d+\.\s/.test(lines[j])) {
        const m = lines[j].match(/^\d+\.\s+(.*)/);
        if (m) items.push(parseInlines(m[1]));
        j++;
      }
      curContainer().children.push({ type: "list", ordered: true, items });
      i = j;
      continue;
    }

    // Unordered list
    if (/^[-*]\s/.test(line)) {
      const items: InlineNode[][] = [];
      let j = i;
      while (j < lines.length && /^[-*]\s/.test(lines[j])) {
        const m = lines[j].match(/^[-*]\s+(.*)/);
        if (m) items.push(parseInlines(m[1]));
        j++;
      }
      curContainer().children.push({ type: "list", ordered: false, items });
      i = j;
      continue;
    }

    // Paragraph: collect consecutive non-block lines
    const para: string[] = [];
    let j = i;
    while (j < lines.length) {
      const ln = lines[j];
      const nextLn = lines[j + 1];
      if (isBlockStarter(ln, nextLn) || j > i && doctestDirective.test(ln)) break;
      para.push(ln);
      j++;
    }
    if (para.length > 0) {
      const content = para.join("\n");
      const inlines: InlineNode[] = doctestDirective.test(para[0])
        ? [{ type: "text", text: content }] : parseInlines(content);
      curContainer().children.push({ type: "paragraph", inlines });
    }
    i = j;
  }

  return rootChildren;
}

export function parseNmdAst(source: string): BlockNode {
  const lines = source.replace(/\r\n/g, "\n").replace(/\r/g, "\n").split("\n");
  const children = parseNmdAstFromLines(lines);
  return { type: "document", children };
}

// ===== File Parser =====

function parseFile(filePath: string): { kind: "nmd" | "nepl" | "unknown"; doctests: Doctest[]; rawText: string; docText?: string } {
  const text = fs.readFileSync(filePath, "utf-8");
  if (filePath.endsWith(".n.md") || filePath.endsWith(".md"))
    return { kind: "nmd", ...parseNmdText(text), rawText: text };
  if (filePath.endsWith(".nepl"))
    return { kind: "nepl", ...parseNeplText(text), rawText: text };
  return { kind: "unknown", doctests: [], rawText: text };
}

module.exports = {
  parseFile,
  parseDoctestMeta,
  parseNeplDocumentation,
  parseNmdText,
  parseNeplText,
  parseNmdAst,
  parseInlines,
};

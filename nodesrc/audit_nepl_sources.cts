#!/usr/bin/env node
// 公開 API と利用箇所の移行候補を列挙する。候補だけでは不具合と判定しない。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const child: typeof import("node:child_process") = require("node:child_process");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");

const roots = ["*.nepl", "*.n.md", ":(glob)doc/neplg2/*.md", "nodesrc", ":(exclude)note.n.md"];
const root = path.resolve(__dirname, "..");
const kinds = [
    "typedName", "forwarder", "postfix", "constantCheck", "errorFallback",
    "explicitFlag", "migrationNote", "legacyView", "parentheses",
] as const;
type Kind = typeof kinds[number];
type Context = "implementation" | "example" | "negative" | "contract" | "comment";
type Location = { line: number; context: Context; expectedParentheses?: boolean };
type Finding = Location & { file: string; kind: Kind; symbol: string };
type Row = Location & { code: string };

// コメントを除き、文字列、空文字列、文字を区別する。リテラルも引数の個数に含める。
function codeOnly(text: string): string {
    return text.replace(/"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\/\/.*$/g, token =>
        token.startsWith("//") ? "" : token === '""' ? '""' : token.startsWith('"') ? '"…"' : "'…'");
}

function sourceRows(file: string, text: string) {
    const markdown = file.endsWith(".md");
    const ordinaryMarkdown = markdown && !file.endsWith(".n.md");
    const rows: Row[] = [];
    let fence = "";
    let test: Context = "example";
    let nativeIndent = -1;
    let pendingError = false;
    let expectedParentheses = false;
    const lines = text.split(/\r?\n/);
    for (let index = 0; index < lines.length; index++) {
        const line = index + 1;
        const raw = lines[index];
        const doc = !markdown && raw.match(/^\s*\/\/:\|? ?(.*)$/);
        let contents = raw;
        let context: Context = "implementation";
        if (markdown || doc) {
            contents = doc ? doc[1] : raw;
            const marker = contents.match(/^\s*(`{3,}|~{3,})\s*([^\s]*)/);
            if (marker) {
                if (fence) {
                    if (marker[1][0] === fence[0] && marker[1].length >= fence.length && !marker[2]) {
                        fence = "";
                        pendingError = false;
                        expectedParentheses = false;
                        nativeIndent = -1;
                    }
                } else {
                    fence = marker[1];
                    test = /^nepl(?:g[23])?$/.test(marker[2]) ? (pendingError ? "negative" : "example") : "comment";
                }
                continue;
            }
            if (!fence) {
                if (/^\s*neplg2:test\b/.test(contents)) {
                    pendingError = /\bcompile_fail\b/.test(contents);
                    expectedParentheses = false;
                } else if (ordinaryMarkdown && pendingError && !/^\s*(?:\w+\s*:|$)/.test(contents)) {
                    // 文中で引用した負例の検査条件を、別の段落の用例へ引き継がない。
                    pendingError = false;
                    expectedParentheses = false;
                }
                if (pendingError && /^\s*diag_codes?\s*:\s*parser\.parentheses_not_allowed\s*$/.test(contents)) {
                    expectedParentheses = true;
                }
                // 通常の Markdown では NEPL の用例とその検査条件だけを対象とする。
                if (!ordinaryMarkdown && /暫定|回避策|迂回実装|\b(?:FIXME|TODO|workaround|unimplemented)\b/i.test(contents)) {
                    rows.push({ line, context: "comment", code: contents.trim() });
                }
                continue;
            }
            if (test === "comment") continue;
            context = test;
        } else if (fence) {
            // 文書コメントを離れたら、閉じていないフェンスの状態を次の関数に持ち越さない。
            fence = "";
            pendingError = false;
            expectedParentheses = false;
            nativeIndent = -1;
        }
        if (/^\s*\/\//.test(contents) && /暫定|回避策|迂回実装|\b(?:FIXME|TODO|workaround|unimplemented)\b/i.test(contents)) {
            rows.push({ line, context: "comment", code: contents.trim() });
        }
        const code = codeOnly(contents).trimEnd();
        if (!code.trim() || /^\s*##:/.test(code)) continue;
        const indent = code.length - code.trimStart().length;
        if (nativeIndent >= 0 && indent > nativeIndent) continue;
        nativeIndent = -1;
        if (/^\s*#(?:wasm|llvmir)\s*:/.test(code)) {
            // 指令行は NEPL として検査し、後続の字下げした本文だけを除外する。
            nativeIndent = indent;
        }
        if (/[()]/.test(code) || !code.trimStart().startsWith("#")) {
            rows.push({ line, context, code, expectedParentheses });
        }
    }
    return rows;
}

function snake(name: string) {
    return name.replace(/([A-Z])([A-Z][a-z])/g, "$1_$2")
        .replace(/([a-z0-9])([A-Z])/g, "$1_$2").toLowerCase();
}

// 引数型または結果型を関数名の両端に含む公開宣言を抽出する。
// 型変換、単位の区別、異なる所有権の授受は後続の個別検査で判定する。
function namesType(name: string, signature: string) {
    for (const match of signature.matchAll(/\b(?:[A-Z][a-zA-Z0-9_]+|[iuf]\d+|bool|char|str|unit|usize)\b/g)) {
        const word = snake(match[0]);
        for (const form of [word, word.replaceAll("_", "")]) {
            if (name.startsWith(form + "_") || name.endsWith("_" + form)) return true;
        }
    }
    return false;
}

function inspect(file: string, text: string): Finding[] {
    const result: Finding[] = [];
    if (/\.[cm]?[jt]s$/.test(file)) {
        const index = text.search(/\blegacyTypeSyntaxView\s*\(/);
        if (index !== -1 && !file.endsWith("/nepl_source_view.js")) {
            result.push({ file, line: text.slice(0, index).split("\n").length, kind: "legacyView", context: "contract", symbol: "legacyTypeSyntaxView" });
        }
        return result;
    }
    const rows = sourceRows(file, text);
    for (const [i, row] of rows.entries()) {
        const { line, context, code } = row;
        function record(kind: Kind, symbol: string) {
            result.push({ file, line, context, kind, symbol });
        }
        if (context === "comment") {
            record("migrationNote", code.slice(0, 160));
            continue;
        }
        if (/[()]/.test(code)) {
            const symbol = code.trim().slice(0, 140);
            result.push({ file, line, context, kind: "parentheses", symbol,
                ...(row.expectedParentheses ? { expectedParentheses: true } : {}) });
        }
        const decl = code.match(/^(\s*)pub\s+fn\s+(?:noshadow\s+)?([a-zA-Z_]\w*)\s*(?:<[^>]*>)?\s*%([^\\]+)(\\[^:]+):\s*(.*)$/);
        if (decl) {
            const [, gap, name, signature, args, inline] = decl;
            if (namesType(name, signature)) record("typedName", name);
            const next = rows[i + 1];
            const after = rows[i + 2];
            const single = next && next.context === context && next.code.search(/\S/) > gap.length
                && (!after || after.context !== context || after.code.search(/\S/) <= gap.length);
            const body = inline || (single ? next.code.trim() : "");
            const [callee, ...values] = body.split(/\s+/);
            const inputs = args.split("\\").slice(1).map(s => s.trim()).filter(s => s !== "void");
            if (/^(?:\w+::)*[a-z_]\w*$/.test(callee) && callee !== name
                && inputs.length === values.length && inputs.every((s, k) => s === values[k])) {
                record("forwarder", name + " -> " + callee);
            }
        }
        if (/^\s*(?:pub\s+)?(?:impl|struct|enum|trait|alias)\b/.test(code)) continue;
        const expression = /^\s*(?:pub\s+)?fn\b/.test(code)
            ? code.match(/\\[^:]*:\s*(.*)$/)?.[1] ?? "" : code;
        for (const call of expression.matchAll(/\b([a-z_]\w*(?:::\w+)*)\s*<(?=[.a-zA-Z_&])(?:[^<>\n]|<[^<>\n]*>)+>/g)) {
            const preceding = expression.slice(0, call.index);
            if (/(?:#intrinsic|%|\.|::)\s*$/.test(preceding) || /^(fn|impl|trait|struct|enum|alias)$/.test(call[1])) continue;
            if (/\b(?:pub\s+)?(?:fn|impl|struct|enum|trait|alias)\s+(?:noshadow\s+)?$/.test(preceding)) continue;
            record("postfix", call[0]);
        }
        for (const match of expression.matchAll(/\b(?:assert|check)\s+(?:"(?:…|)"\s+)?true\b/g)) record("constantCheck", match[0]);
        if (/\bResult::Err\s+_\s*:/.test(expression)) {
            const next = rows[i + 1];
            const fallback = expression.split(/\bResult::Err\s+_\s*:/).at(-1)!.trim()
                || (next?.context === context && next.code.search(/\S/) > code.search(/\S/) ? next.code.trim() : "");
            if (fallback && /^(?:""|0|-1|false|true|Option::None|Result::Ok unit|unit);?$/.test(fallback)) {
                record("errorFallback", fallback);
            }
        }
        if (/\b(?:if|while)\s+(?:ne|eq)\s+\w*(?:flag|enabled|valid|found|ready|active|done|present|success|failed)\s+[01]\b/.test(expression)) {
            record("explicitFlag", expression.trim().slice(0, 120));
        }
    }
    return result;
}

function areaOf(file: string) {
    const [root, directory, rest] = file.split("/");
    if (root === "stdlib" || root === "doc" || root === "nepl-core") {
        return rest == null ? root : root + "/" + directory;
    }
    return root;
}

function scan() {
    const files = child.execFileSync("git", ["ls-files", "-co", "--exclude-standard", "-z", "--", ...roots],
        { cwd: root, encoding: "utf8", maxBuffer: 8 * 1024 * 1024 }).split("\0").filter(file =>
            /\.(?:nepl|n\.md)$/.test(file) || /^doc\/neplg2\/[^/]+\.md$/.test(file)
            || /^nodesrc\/(?:[^/]+\/)*test_[^/]+\.[cm]?[jt]s$/.test(file));
    const findings: Finding[] = [];
    const counts: Record<string, number> = {};
    for (const file of [...new Set(files)].sort()) {
        if (!fs.existsSync(path.join(root, file))) continue;
        const area = areaOf(file);
        counts[area] = (counts[area] || 0) + 1;
        findings.push(...inspect(file, fs.readFileSync(path.join(root, file), "utf8")));
    }
    return { counts, findings };
}

if (require.main === module) {
    const args = process.argv.slice(2);
    assert.ok(args.every(x => x === "--json"), "node nodesrc/audit_nepl_sources.cts [--json]");
    const { counts, findings } = scan();
    if (args.includes("--json")) {
        console.log(JSON.stringify({ counts, findings }, null, 2));
    } else {
        console.table(Object.entries(counts).map(([area, files]) => {
            const rows = findings.filter(f => areaOf(f.file) === area && f.context !== "negative");
            return { area, files, ...Object.fromEntries(kinds.map(kind => [kind, rows.filter(r => r.kind === kind).length])) };
        }));
    }
}
module.exports = { inspect, scan };
export type Audit = { inspect: typeof inspect; scan: typeof scan };

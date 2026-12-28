"use strict";

// 字下げの等しい文書と宣言を対応付ける。判定は nepl-core の lexer、parser、target_gate に従う。
const TARGETS = new Set([
    "wasm", "bare_wasm", "wasi", "wasix", "llvm", "core", "std",
    "linux", "win", "windows", "mac", "darwin", "macos",
]);

function declarationAttribute(code) {
    if (code === "#test" || /^#if\[profile=(debug|release)\]$/.test(code)) return true;
    const target = code.match(/^#if\[target=([^\]]+)\]$/);
    return !!target && target[1].split(/[&|]/).every(part => TARGETS.has(part.trim()));
}

function declarationHead(code) {
    const head = code.match(/^(?:pub\s+)?(?:linear\s+(?=enum\s))?(fn|struct|enum|trait)\s+([\p{L}_][\p{L}\p{N}_]*)(?:\s*(<[^>]*>))?/u);
    if (head) return { kind: head[1], name: head[2], typeInfo: head[1] === "fn" ? head[3] : undefined };
    if (/^impl(?:\s|<)/.test(code)) {
        const name = code.split("//", 1)[0].trimEnd().replace(/:$/, "");
        return { kind: "impl", name };
    }
    const binding = code.match(/^let\s+(?:mut\s+)?([\p{L}_][\p{L}\p{N}_]*)/u);
    return binding && { kind: "let", name: binding[1] };
}

function neplDocLine(raw) {
    const match = raw.match(/^\s*\/\/(?::|\/(?!\/))(\|)? ?(.*)$/);
    return match ? (match[1] || "") + match[2] : null;
}

function collectNeplDocumentation(lines) {
    const blocks = [];
    let pending = null;
    let memberIndent = null;
    let moduleHeader = true;
    const finish = (index, head) => {
        if (!pending) return;
        blocks.push({
            ...head,
            declaration: head && head.kind !== "module" ? index : null,
            sourceLines: pending.sourceLines,
        });
        pending = null;
    };

    for (let index = 0; index < lines.length; index += 1) {
        const raw = index === 0 ? lines[index].replace(/^\uFEFF/, "") : lines[index];
        const code = raw.trimStart();
        if (!code) continue;
        const indent = raw.length - code.length;
        const isDoc = neplDocLine(raw) !== null;
        if (!isDoc && code.startsWith("//")) continue;
        if (memberIndent !== null && indent <= memberIndent) memberIndent = null;
        if (pending && indent !== pending.indent) finish(index, null);

        if (isDoc) {
            pending ??= { indent, sourceLines: [], conditional: false };
            pending.sourceLines.push(raw);
            continue;
        }
        if (memberIndent === null && code.startsWith("#") &&
            declarationAttribute(code.split("//", 1)[0].trimEnd())) {
            if (pending) pending.conditional = true;
            continue;
        }

        if (!pending && /^#indent\s+/.test(code)) continue;
        const isDirective = /^(?:pub\s+)?#(?:entry|import|target|use|capability|indent|extern|wasm|llvmir|include|prelude|no_prelude)\b/.test(code);
        const head = moduleHeader && !indent && isDirective ? { kind: "module" } : declarationHead(code);
        moduleHeader = false;
        if (head && (head.kind === "impl" || head.kind === "trait")) memberIndent = indent;
        // let は文書表示用の見出しとして維持し、条件付き宣言とは区別する。
        finish(index, pending?.conditional && head?.kind === "let" ? null : head);
    }
    finish(lines.length, moduleHeader && pending?.indent === 0 ? { kind: "module" } : null);
    return blocks;
}

// コードフェンス中の文字列は見出しに使わず、宣言名と既存の見出しを優先する。
function renderNeplDocBlock(block) {
    const lines = block.sourceLines.map(neplDocLine);
    let fenced = false;
    const heading = lines.findIndex(line => {
        if (/^\s*```/.test(line)) fenced = !fenced;
        return !fenced && /^#{1,6}\s/.test(line);
    });
    const kind = block.kind;
    if (!kind) return lines;
    const attr = `{kind=${kind}${block.typeInfo ? " type=" + block.typeInfo : ""}}`;
    if (heading !== -1) {
        lines[heading] += " " + attr;
    } else if (kind === "module") {
        if (/^[a-zA-Z0-9_.]+:/.test(lines[0]) && !lines[0].startsWith("neplg2:")) {
            lines[0] = `# ${lines[0]} ${attr}`;
        }
    } else {
        const label = lines[0].match(/^\|?([a-zA-Z0-9_.]+):\s?(.*)$/);
        if (label && label[1] !== "neplg2") {
            lines[0] = `## ${label[1]} ${attr}`;
            if (label[2].trim()) lines.splice(1, 0, label[2]);
        } else {
            lines.unshift(`## ${block.name || "[unknown]"} ${attr}`);
        }
    }
    return lines;
}

module.exports = { collectNeplDocumentation, neplDocLine, renderNeplDocBlock };

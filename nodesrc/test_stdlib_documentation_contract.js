#!/usr/bin/env node
"use strict";

const fs = require("node:fs");
const path = require("node:path");
const { collectNeplDocumentation } = require("./nepl_documentation");
const { parseNeplDocumentation } = require("./parser");

const ROOT = path.resolve(__dirname, "..");
const STDLIB_ROOTS = [
    path.join(ROOT, "stdlib", "core"),
    path.join(ROOT, "stdlib", "alloc"),
    path.join(ROOT, "stdlib", "std"),
];

const BASELINE = {
    files: 546,
    moduleNoDoc: 0,
    moduleNoDoctest: 286,
    declarations: 6777,
    declarationNoDoc: 2756,
    declarationNoDoctest: 1826,
    publicDeclarationNoDoctest: 1673,
    privateDeclarationNoDoctest: 153,
};

function assert(condition, message) {
    if (!condition) {
        throw new Error(message);
    }
}

function walkNeplFiles(dir) {
    const files = [];
    if (!fs.existsSync(dir)) {
        return files;
    }
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
        const child = path.join(dir, entry.name);
        if (entry.isDirectory()) {
            files.push(...walkNeplFiles(child));
        } else if (entry.isFile() && entry.name.endsWith(".nepl")) {
            files.push(child);
        }
    }
    return files;
}

function toRepoPath(filePath) {
    return path.relative(ROOT, filePath).split(path.sep).join("/");
}

function declarationAt(line) {
    return line.match(/^\s*(?:pub\s+)?(?:linear\s+(?=enum\s))?(fn|struct|enum|trait)\s+([A-Za-z_][A-Za-z0-9_]*)\b/);
}

function indentOf(line) {
    const match = line.match(/^(\s*)/);
    return match ? match[1].length : 0;
}

function implHeaderAt(line) {
    return line.match(/^\s*impl(?:\b|<)/);
}

const stats = {
    files: 0,
    moduleNoDoc: 0,
    moduleNoDoctest: 0,
    declarations: 0,
    declarationNoDoc: 0,
    declarationNoDoctest: 0,
    publicDeclarationNoDoctest: 0,
    privateDeclarationNoDoctest: 0,
    declarationsWithCheckedExamples: 0,
};
const samples = [];

function sample(message) {
    if (samples.length < 40) {
        samples.push(message);
    }
}

for (const filePath of STDLIB_ROOTS.flatMap(walkNeplFiles).sort()) {
    stats.files += 1;
    const text = fs.readFileSync(filePath, "utf8").replace(/\r\n/g, "\n");
    const lines = text.split("\n");
    const blocks = collectNeplDocumentation(lines);
    const { registered, runnable } = parseNeplDocumentation(text, blocks);
    const moduleDoc = blocks.find(block => block.kind === "module");
    const declarationDocs = new Map(blocks
        .filter(block => block.declaration !== null)
        .map(block => [block.declaration, block]));
    if (!moduleDoc) {
        stats.moduleNoDoc += 1;
        sample(`${toRepoPath(filePath)}: module doc is missing`);
    } else if (!registered.has(moduleDoc)) {
        stats.moduleNoDoctest += 1;
    }

    let implBlockIndent = null;
    let traitBlockIndent = null;
    for (let index = 0; index < lines.length; index += 1) {
        const line = lines[index];
        const trimmed = line.trim();
        const indentation = indentOf(line);
        const startsImpl = implHeaderAt(line);
        const startsTraitDeclaration = /^\s*(?:pub\s+)?trait\b/.test(line);
        if (
            implBlockIndent !== null
            && trimmed !== ""
            && !trimmed.startsWith("//:")
            && indentation <= implBlockIndent
            && !startsImpl
        ) {
            implBlockIndent = null;
        }
        if (startsImpl) {
            implBlockIndent = indentation;
            continue;
        }
        if (
            traitBlockIndent !== null
            && trimmed !== ""
            && !trimmed.startsWith("//:")
            && indentation <= traitBlockIndent
            && !startsTraitDeclaration
        ) {
            traitBlockIndent = null;
        }
        if (traitBlockIndent !== null && !startsTraitDeclaration) {
            continue;
        }
        if (implBlockIndent !== null) {
            continue;
        }
        const declaration = declarationAt(line);
        if (!declaration) {
            continue;
        }
        stats.declarations += 1;
        const doc = declarationDocs.get(index);
        if (runnable.has(doc)) stats.declarationsWithCheckedExamples += 1;
        if (!doc) {
            stats.declarationNoDoc += 1;
            sample(
                `${toRepoPath(filePath)}:${index + 1}: ${declaration[1]} ${declaration[2]} doc is missing`,
            );
        } else if (!registered.has(doc)) {
            stats.declarationNoDoctest += 1;
            if (line.trimStart().startsWith("pub ")) {
                stats.publicDeclarationNoDoctest += 1;
            } else {
                stats.privateDeclarationNoDoctest += 1;
            }
        }
        if (declaration[1] === "trait") {
            traitBlockIndent = indentation;
        }
    }
}

assert(stats.files >= BASELINE.files, `stdlib file count decreased unexpectedly: ${stats.files} < ${BASELINE.files}`);
assert(
    stats.declarations >= BASELINE.declarations,
    `stdlib declaration count decreased unexpectedly: ${stats.declarations} < ${BASELINE.declarations}`,
);
assert(stats.moduleNoDoc === 0, `stdlib module docs must not be missing: ${stats.moduleNoDoc}`);
assert(
    stats.moduleNoDoctest <= BASELINE.moduleNoDoctest,
    `stdlib module doctest gaps increased: ${stats.moduleNoDoctest} > ${BASELINE.moduleNoDoctest}`,
);
assert(
    stats.declarationNoDoc <= BASELINE.declarationNoDoc,
    `stdlib declaration doc gaps increased: ${stats.declarationNoDoc} > ${BASELINE.declarationNoDoc}`,
);
assert(
    stats.declarationNoDoctest <= BASELINE.declarationNoDoctest,
    `stdlib declaration doctest gaps increased: ${stats.declarationNoDoctest} > ${BASELINE.declarationNoDoctest}`,
);
assert(
    stats.publicDeclarationNoDoctest <= BASELINE.publicDeclarationNoDoctest,
    `stdlib public declaration doctest gaps increased: ${stats.publicDeclarationNoDoctest} > ${BASELINE.publicDeclarationNoDoctest}`,
);
assert(
    stats.privateDeclarationNoDoctest <= BASELINE.privateDeclarationNoDoctest,
    `stdlib private declaration doctest gaps increased: ${stats.privateDeclarationNoDoctest} > ${BASELINE.privateDeclarationNoDoctest}`,
);

console.log("stdlib documentation contract baseline ok");
console.log(JSON.stringify(stats, null, 2));
if (samples.length > 0) {
    console.log("sample gaps:");
    for (const line of samples) {
        console.log(`- ${line}`);
    }
}

// CLI と共通のソースを使い、Web 版のバイト位置、行・列と修正案を照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { loadCompilerFromCandidates } = require("./compiler_loader.js");
const { candidateDistDirs } = require("./util_paths.js");

type Site = {
    file_path: string;
    start: number;
    end: number;
    start_line: number;
    start_col: number;
    end_line: number;
    end_col: number;
};

type Report = {
    code: string;
    severity: string;
    primary: Site;
    secondary: { span: Site; message: string }[];
    helps: string[];
};

const entry = "/virtual/entry.nepl";

function checkSite(source: string, site: Site, expected: string): void {
    const encoded = Buffer.from(source);
    assert.equal(site.file_path, entry);
    assert.equal(encoded.subarray(site.start, site.end).toString(), expected);
    const lines = encoded.subarray(0, site.start).toString().split("\n");
    assert.equal(site.start_line, lines.length - 1);
    assert.equal(site.start_col, lines[lines.length - 1].length);
    assert.equal(site.end_line, site.start_line);
    assert.equal(site.end_col, site.start_col + expected.length);
}

const fixtures = [
    ["missing", "type.impl.missing_trait_method", "Mapper", ["convert"], ["fn convert %fn bool fn i32 i32"]],
    ["signature", "type.impl.method_signature_mismatch", "fn bool fn bool i32", ["convert"], ["%fn bool fn i32 i32"]],
    ["ambiguous", "type.overload.ambiguous", "read", ["read", "read"], ["%Result bool i32", "%Result i32 i32"]],
    ["branches", "type.if.branches_mismatch", ";", ["37"], ["remove the final `;`"]],
] as const;

for (const [name, code, primary, secondary, suggestions] of fixtures) {
    test(`Web 版の ${code} が両方の位置と修正案を保持する`, async () => {
        const { api } = await loadCompilerFromCandidates(candidateDistDirs());
        const file = path.resolve(__dirname, "../nepl-cli/tests/fixtures/diagnostics", `${name}.nepl`);
        const input = fs.readFileSync(file, "utf8");
        for (const newline of ["\n", "\r\n"]) {
            const source = input.replace(/\r?\n/g, newline);
            const { diagnostics }: { diagnostics: Report[] } = api.analyze_semantics_with_vfs(entry, source, {});
            const errors = diagnostics.filter(d => d.severity === "error");
            assert.deepEqual(errors.map(d => d.code), [code]);
            const error = errors[0];
            checkSite(source, error.primary, primary);
            assert.equal(error.secondary.length, secondary.length);
            assert.equal(new Set(error.secondary.map(s => s.span.start)).size, secondary.length);
            error.secondary.forEach(({ span, message }, i) => {
                checkSite(source, span, secondary[i]);
                assert.ok(message.length > 0);
                assert.notEqual(span.start, error.primary.start);
            });
            for (const suggestion of suggestions) {
                assert.ok(error.helps.some(help => help.includes(suggestion)), JSON.stringify(error.helps));
            }
        }
    });
}

// CLI と共通のソースを使い、Web 版のバイト位置、行・列と修正案を照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const fs: typeof import("node:fs") = require("node:fs");
const path: typeof import("node:path") = require("node:path");
const { spawnSync }: typeof import("node:child_process") = require("node:child_process");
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
    message: string;
    notes: string[];
    primary: Site;
    secondary: { span: Site; message: string }[];
    helps: string[];
};

const entry = "/virtual/entry.nepl";

function checkSite(source: string, site: Site, expected: string, file = entry): void {
    const bytes = Buffer.from(source);
    assert.equal(site.file_path, file);
    assert.equal(bytes.subarray(site.start, site.end).toString().replace(/\r\n/g, "\n"), expected);
    // Web の桁は Unicode スカラー値で数える。改行をまたぐときは両端を独立に調べる。
    for (const [offset, line, column] of [
        [site.start, site.start_line, site.start_col],
        [site.end, site.end_line, site.end_col],
    ]) {
        const prefix = bytes.subarray(0, offset).toString();
        assert.equal(Buffer.byteLength(prefix), offset);
        const lines = prefix.split("\n");
        assert.equal(line, lines.length - 1);
        assert.equal(column, Array.from(lines[lines.length - 1]).length);
    }
}

function compilerText(api: { compile_source_with_vfs(path: string, source: string, vfs: object): unknown }, source: string): string {
    try {
        api.compile_source_with_vfs(entry, source, {});
    } catch (error) {
        return String(error instanceof Error ? error.message : error).replace(/\x1b\[[\d;]*m/g, "").trim();
    }
    assert.fail("compilation unexpectedly succeeded");
}

// NEPL_CLI の指定時は同じ入力ファイルをネイティブ版でも検査する。
function checkCli(file: string, web: string): void {
    const cli = process.env.NEPL_CLI;
    if (!cli) return;
    const result = spawnSync(cli, ["--check", "-i", file], { encoding: "utf8" });
    assert.ifError(result.error);
    assert.notEqual(result.status, 0);
    const text = result.stderr.replace(/\r\n/g, "\n")
        .replace(/\nError: compilation failed\s*$/, "").replaceAll(file, entry).trim();
    assert.equal(text, web);
}

const fixtures = [
    ["missing", "type.impl.missing_trait_method", "Mapper", ["convert"], ["fn convert %fn bool fn i32 i32"]],
    ["signature", "type.impl.method_signature_mismatch", "fn bool fn bool i32", ["convert"], ["%fn bool fn i32 i32"]],
    ["ambiguous", "type.overload.ambiguous", "read", ["read", "read"], ["%Result bool i32", "%Result i32 i32"]],
    ["branches", "type.if.branches_mismatch", ";", ["37"], ["remove the final `;`"]],
    ["argument", "type.overload.no_match", "\"型🧪\"", ["choose", "choose"], ["argument 2"]],
    ["result", "type.overload.no_match", "choose", ["%str", "choose", "choose"], ["%i32"]],
    ["multiline", "type.overload.no_match", "let y \"変数🍎\"\n        y", ["1", "choose"], ["both arguments"]],
    ["moved", "resource.cell.moved", "owner", ["owner"], ["before moving it"]],
    ["unconsumed", "resource.move.linear_unconsumed", "let owner Ticket::Open 9", [""], ["pass it to a consuming operation"]],
    ["shared", "resource.borrow.assign_during_shared", "set x", ["&x"], ["last use"]],
    ["mutable", "resource.borrow.borrow_during_unique", "&x", ["&mut x"], ["last use"]],
    ["escape", "lexer.string.invalid_escape", "\\あ", [], []],
] as const;

for (const [name, code, primary, secondary, suggestions] of fixtures) {
    test(`${name} の ${code} が位置、原因、修正案を保持する`, async () => {
        const { api } = await loadCompilerFromCandidates(candidateDistDirs());
        const file = path.resolve(__dirname, "../nepl-cli/tests/fixtures/diagnostics", `${name}.nepl`);
        const input = fs.readFileSync(file, "utf8");
        for (const newline of ["\n", "\r\n"]) {
            const source = input.replace(/\r?\n/g, newline);
            const analysis = api.analyze_semantics_with_vfs(entry, source, {});
            assert.equal(analysis.ok, false);
            const diagnostics: Report[] = analysis.diagnostics;
            if (code.startsWith("resource.")) {
                assert.ok(analysis.expressions.length > 0);
                assert.ok(analysis.functions.length > 0);
                const direct = api.analyze_semantics(source);
                assert.equal(direct.ok, false);
                assert.deepEqual(direct.diagnostics.map((d: Report) => d.code), [code]);
            }
            const errors = diagnostics.filter(d => d.severity === "error");
            assert.deepEqual(errors.map(d => d.code), [code]);
            const error = errors[0];
            const text = compilerText(api, source);
            assert.ok(text.includes(`error[${code}]: ${error.message}`), text);
            assert.ok(text.includes(`${entry}:${error.primary.start_line + 1}:${error.primary.start_col + 1}`), text);
            for (const note of error.notes) assert.ok(text.includes(`note: ${note}`), text);
            for (const help of error.helps) assert.ok(text.includes(`help: ${help}`), text);
            if (source === input) checkCli(file, text);
            if (name === "multiline") assert.match(text, /11 \|         y\n\s+\| \^+/);
            checkSite(source, error.primary, primary);
            assert.equal(error.secondary.length, secondary.length);
            assert.equal(new Set(error.secondary.map(s => s.span.start)).size, secondary.length);
            error.secondary.forEach(({ span, message }, i) => {
                checkSite(source, span, secondary[i]);
                assert.ok(message.length > 0 && text.includes(message), text);
                assert.notEqual(span.start, error.primary.start);
            });
            for (const suggestion of suggestions) {
                assert.ok(error.helps.some(help => help.includes(suggestion)), JSON.stringify(error.helps));
            }
        }
    });
}

test("依存先の字句エラーが読み込み失敗の診断で上書きされない", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const dependency = "/virtual/dependency.nepl";
    const source = '#target core\n#no_prelude\n#import "./dependency" as *\n';
    const body = '#no_prelude\r\npub fn value %fn void str \\void: "🍎\\あ"\r\n';
    const vfs = { [dependency]: body };
    for (const report of [
        api.analyze_semantics_with_vfs(entry, source, vfs),
        api.analyze_name_resolution_with_vfs(entry, source, vfs, {}),
    ]) {
        assert.equal(report.ok, false);
        assert.deepEqual(report.diagnostics.map((d: Report) => d.code), ["lexer.string.invalid_escape"]);
        checkSite(body, report.diagnostics[0].primary, "\\あ", dependency);
    }
});

test("競合する生きた借用だけを開始位置の順に一度ずつ示す", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const prefix = `#entry main
#target core
#no_prelude
fn read %fn &i32 i32 \\_: 0
fn pair %fn &i32 fn &i32 i32 \\_\\_: 0
fn main %fn void i32 \\void:
    let mut x 1
`;
    // 数字は本文に現れる &x のうち、今回の代入を妨げるものの添字を表す。
    for (const [body, live] of [
        ["let older &x\nlet n read older\nlet view &x\nset x 2\nread view", [1]],
        ["let a &x\nlet b &x\nset x 2\npair a b", [0, 1]],
        ["let a &x\nlet b a\nset x 2\npair a b", [0]],
        ["let y 3\nlet a &y\nlet b &x\nset x 2\npair a b", [0]],
        ["let a if true &x &x\nset x 2\nread a", [0, 1]],
        ["let view &x\nlet n read view\nset x 2\nx", []],
    ] as const) {
        const source = prefix + "    " + body.replaceAll("\n", "\n    ") + "\n";
        const analysis = api.analyze_semantics_with_vfs(entry, source, {});
        const errors = (analysis.diagnostics as Report[]).filter(d => d.severity === "error");
        assert.equal(analysis.ok, live.length === 0, body);
        if (live.length === 0) {
            assert.deepEqual(errors, []);
            continue;
        }
        assert.deepEqual(errors.map(d => d.code), ["resource.borrow.assign_during_shared"]);
        const starts = Array.from(source.matchAll(/&x/g), m => Buffer.byteLength(source.slice(0, m.index)));
        const labels = errors[0].secondary;
        assert.deepEqual(labels.map(label => label.span.start), live.map(i => starts[i]), body);
        for (const label of labels) {
            checkSite(source, label.span, "&x");
            assert.equal(label.message, "this borrow starts here");
        }
    }
});

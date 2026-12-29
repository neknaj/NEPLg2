#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const { collectNeplDocumentation, renderNeplDocBlock } = require("./nepl_documentation");
const { parseFile, parseNeplText, parseNmdText, parseNmdAst, parseNeplDocumentation } = require("./parser");
const { renderHtml } = require("./html_gen");
const { collectTestCases } = require("./tests");
const path = require("node:path");

const gate = "#if[profile=debug]";
const doc = "//: example: 説明";
const guard = "#if[target=bare_wasm | wasi & core]";
for (const visibility of ["", "pub "]) {
    const decl = visibility + "fn example %fn void i32 \\void: 0";
    for (const part of [
        [doc],
        [doc, gate],
        [gate, doc],
        [guard, doc, "#test", gate],
        [doc, "", "// 通常のコメント", guard, "//// 装飾", gate, "#test"],
    ]) {
        const lines = ["\uFEFF#indent 4", ...part, decl];
        const [block] = collectNeplDocumentation(lines);
        assert.equal(block.declaration, lines.length - 1);
        assert.equal(block.kind, "fn");
        assert.equal(block.name, "example");
        assert.deepEqual(renderNeplDocBlock(block), ["## example {kind=fn}", "説明"]);
        assert.equal(parseNeplText(lines.join("\r\n")).docText, "## example {kind=fn}\n説明\n");
    }
}

// 条件の両側の文書を連結し、空の文書行は段落区切りとして残す。
{
    const text = [
        "#indent 4", "//: # 例", "#test", '#import "core/result" as *',
        "/// # 関数", gate, "//:", "//: 本文", guard,
        "/// neplg2:test", "//: ret: 4", "//: ```neplg2",
        "///| #entry main", "//:| #target core", "//: fn main %fn void i32 \\void: 4", "/// ```",
        "pub fn sample <.T> %fn .T .T \\x: x",
    ].join("\n");
    const parsed = parseNeplText(text);
    assert.match(parsed.docText, /^# 例 \{kind=module\}\n# 関数 \{kind=fn type=<\.T>\}\n\n本文\n/);
    assert.equal(parsed.doctests.length, 1);
    assert.equal(parsed.doctests[0].ret, 4);
    assert.equal(parsed.doctests[0].code, "#entry main\n#target core\nfn main %fn void i32 \\void: 4\n");
    assert.deepEqual(parsed.doctests[0].hiddenMap, [true, true, false]);
}

// 実際の CLI 例の引数と複数行出力を、文書テストと同じ改行位置で表示する。
{
    const parsed = parseFile(path.resolve(__dirname, "../examples/nm.nepl"));
    const help = parsed.doctests.find(test => test.tags.includes("nm_help"));
    assert.deepEqual(help.argv, ["--help"]);
    assert.match(help.stdout, /\n\nUsage:\n  nm \[--ast\|--html\]\n/);
    const html = renderHtml(parseNmdAst(parsed.docText));
    assert.match(html, />argv<\/span><pre[^>]*><code>\[&quot;--help&quot;\]<\/code><\/pre>/);
    assert.ok(html.includes("<samp>" + help.stdout + "</samp>"));
    assert.doesNotMatch(html, />mlstr:<\/samp>/);
}

// 引数と複数の入出力欄が連続しても、空行、字下げ、末尾の空白を維持する。
{
    const text = [
        "neplg2:test[stream]",
        'argv: ["", "冬 空", "<&>"]',
        "stdin: mlstr:",
        "    ##:",
        "    ##:   A & B ",
        "stdout: mlstr:",
        "    ##: <雪>",
        "    ##:     `code`",
        "    ##:",
        "stderr: mlstr:",
        "    ##: a & b",
        "exit_code: 7",
        "```neplg2",
        "| #entry main",
        "| #target std",
        "fn main %fn void i32 \\void: 7",
        "```",
    ].join("\r\n");
    const [test] = parseNmdText(text).doctests;
    assert.deepEqual(test.argv, ["", "冬 空", "<&>"]);
    assert.equal(test.stdin, "\n  A & B \n");
    assert.equal(test.stdout, "<雪>\n    `code`\n\n");
    assert.equal(test.stderr, "a & b\n");
    const html = renderHtml(parseNmdAst(text));
    assert.ok(html.includes('[&quot;&quot;,&quot;冬 空&quot;,&quot;&lt;&amp;&gt;&quot;]'));
    assert.ok(html.includes("<code>\n  A &amp; B \n</code>"));
    assert.ok(html.includes("&lt;雪&gt;\n    `code`\n\n</samp>"));
    assert.ok(html.includes("a &amp; b\n</samp>"));
    assert.match(html, />exit_code<\/span><pre[^>]*><code>7<\/code><\/pre>/);
    assert.equal(html.match(/class="nm-hidden"/g)?.length, 2);
}

// 文書中の空行を省いた場合も、隣り合うテストを別の欄に表示する。
{
    const parsed = parseNeplText([
        "//: # 復帰文字",
        "//: neplg2:test[first]",
        '//: stdin: "A\\rB"',
        "//: neplg2:test[second]",
        '//: stdin: "C"',
        "#entry main",
    ].join("\n"));
    assert.deepEqual(parsed.doctests.map(t => t.stdin), ["A\rB", "C"]);
    const html = renderHtml(parseNmdAst(parsed.docText));
    assert.equal(html.match(/class="nm-badge-main">TEST/g)?.length, 2);
    assert.match(html, /<code>A&#13;B<\/code>/);
    assert.match(html, /<code>C<\/code>/);
}

// 関数の別名、線型の列挙型、trait、impl でも直前の条件列を維持する。
for (const [decl, kind] of [
    ["pub fn example sample", "fn"],
    ["pub struct Example:", "struct"],
    ["enum Example:", "enum"],
    ["pub linear enum Example:", "enum"],
    ["pub trait Example:", "trait"],
    ["impl Example for i32:", "impl"],
]) {
    const [block] = collectNeplDocumentation([doc, "#test", guard, decl]);
    assert.equal(block.kind, kind);
    assert.equal(block.declaration, 3);
}

// 別の指令や式、異なる字下げ、無効な条件を挟むと次の関数には付かない。
for (const boundary of [
    '#import "core/result" as *', "#target std", "#indent 4", "#no_prelude",
    "unit", "let count 2", "    " + gate, "#test other",
    "#if[profile=testing]", "#if[target=wasm|]", "#if[target=unknown]", "#if[target=wasm&&llvm]",
]) {
    const lines = [doc, boundary, "pub fn example %fn void i32 \\void: 0"];
    assert.equal(collectNeplDocumentation(lines).some(block => block.declaration === 2), false, boundary);
}
for (const item of ["trait Rule:", "impl Rule for i32:"]) {
    const lines = [item, "    " + doc, "    " + gate, "    fn example %fn void i32 \\void: 0"];
    assert.equal(collectNeplDocumentation(lines).some(block => block.declaration === 3), false, item);
}
assert.equal(parseNeplText("//: 同じ値を照合する。\nimpl Eq for u32:\n").docText,
    "## impl Eq for u32 {kind=impl}\n同じ値を照合する。\n");
assert.equal(collectNeplDocumentation(["//// 罫線", "fn f %fn void i32 \\void: 0"]).length, 0);
assert.equal(collectNeplDocumentation(["#indent 4", "//: # 末尾"])[0].kind, "module");
assert.equal(collectNeplDocumentation(["#target core", "//: # 末尾"])[0].kind, undefined);
assert.equal(parseNeplText("//: 添字を返す。\npub fn position %fn void i32 \\void: 0\n").docText,
    "## position {kind=fn}\n添字を返す。\n");

// 参照先の宣言が後にある場合も、隠し行と期待値を元の実行例から取得する。
const example = [
    "//: neplg2:test",
    "//: case: direct_value",
    "//: ret: 7",
    "//: ```neplg2",
    "//:| #entry main",
    "//:| #target core",
    "//: fn main %fn void i32 \\void: 7",
    "//: ```",
    "fn value %fn void i32 \\void: 7",
].join("\n");
const documented = (target, name = "sample") =>
    "//: 共有する実行例。\n//: neplg2:example " + target + "\nfn " + name + " %fn void i32 \\void: 7\n";
{
    const text = documented("#direct_value") + example;
    const parsed = parseNeplText(text);
    assert.equal(parsed.doctests.length, 1);
    assert.deepEqual(parsed.doctests[0].hiddenMap, [true, true, false]);
    const html = renderHtml(parseNmdAst(parsed.docText));
    assert.equal(html.match(/id="example-direct_value"/g)?.length, 1);
    assert.equal(html.match(/href="#example-direct_value"/g)?.length, 1);
    assert.throws(() => parseNeplText(text.replace("ret: 7", "")), /check its result/);
    assert.throws(() => parseNeplText(text.replace("neplg2:test", "neplg2:test[skip]")), /must run/);
    assert.throws(() => parseNeplText(text.replace("case:", "case: one\n//: case:")), /duplicate/);
    assert.throws(() => parseNeplText(text.replace("case: direct_value", "case: Bad ID")), /invalid/);
    assert.throws(() => parseNeplText(text + "\n" + example), /duplicate/);
    assert.throws(() => parseNeplText(documented("#missing")), /unknown/);
    assert.throws(() => parseNmdText("neplg2:test\ncase: x\nret: 1\n"), /missing code/);
    assert.throws(() => parseNmdText("neplg2:test\ncase: x\n```neplg2\n"), /unclosed/);
    for (const target of ["../tests/a.n.md#x", "tests/../a.n.md#x", "https://example.org/tests/a.n.md#x",
        "/tmp/tests/a.n.md#x", "tests/a.nepl#x", "a", "tests/a.n.md#"]) {
        assert.throws(() => parseNeplText(documented(target)), /invalid doctest/);
    }
    const quoted = [
        "//: `neplg2:test` の書式を示す。", "//: ````text",
        "//: neplg2:example #missing", "//: neplg2:test", "//: ```neplg2",
        "//: fn main %fn void i32 \\void: 7", "//: ```", "//: ````",
        "fn sample %fn void i32 \\void: 7",
    ].join("\n");
    const blocks = collectNeplDocumentation(quoted.split("\n"));
    const read = parseNeplDocumentation(quoted, blocks);
    assert.equal(read.doctests.length, 0);
    assert.equal(read.registered.size, 0);
    assert.match(read.docText, /neplg2:example #missing/);
}

// 同じ例の ID と実行条件は、元のファイルと参照元の指定順に依存しない。
{
    const file = "tests/stdlib/gui_font_registered_face_simple_glyph_indexed_stroke_coverage_scan.n.md";
    const id = "stroke_coverage_resume_after_write_failure";
    const target = file + "#" + id;
    const external = path.resolve(__dirname, "..", file);
    const expected = parseFile(external).doctests[1];
    assert.equal(expected.example.id, id);
    const { doctests, docText } = parseNeplText(
        documented(target) + documented(target, "again") + example,
    );
    assert.equal(doctests.length, 2);
    assert.equal(doctests[0].example.id, "direct_value");
    assert.deepEqual(doctests[1], { ...expected, origin: { file: external, index: 2 } });
    const html = renderHtml(parseNmdAst(docText));
    assert.equal(html.split('href="#example-' + id + '"').length, 3);
    assert.equal(html.split('id="example-' + id + '"').length, 2);
    assert.doesNotMatch(html, /neplg2:example/);
    const module = path.resolve(__dirname, "../stdlib/alloc/gui/font/registered_face/simple_glyph/indexed/stroke_source_contour.nepl");
    const direct = collectTestCases([external]);
    const combined = collectTestCases([module, external]);
    assert.deepEqual(combined, collectTestCases([external, module]));
    assert.deepEqual(combined.filter(test => test.file === direct[0].file), direct);
    assert.equal(new Set(combined.map(test => test.id)).size, combined.length);
}

console.log("NEPL declaration documentation regression passed");

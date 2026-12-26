#!/usr/bin/env node
// 出力した JSON を JavaScript で復号し、変換前の文字列と比較する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile, run }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");

function literal(s: string): string {
    return '"' + s.replace(/[\u0000-\u001f"\\]/g,
        ch => "\\x" + ch.charCodeAt(0).toString(16).padStart(2, "0")) + '"';
}

function lines(source: string): string[] {
    const { result, output, requests } = run(compile(source), ({ bytes }) => ({ count: bytes.length }));
    assert.equal(result, 0);
    assert.ok(requests.every(({ fd }) => fd === 1));
    assert.ok(output.endsWith("\n"));
    return output.slice(0, -1).split("\n");
}

const controls = Array.from({ length: 32 }, (_, i) => String.fromCharCode(i)).join("");
const sample = '前𠮷e\u0301' + controls + '"\\/あ後';

test("JSON の本文、引用、配列とオブジェクトのキーが全制御文字を保持する", () => {
    const output = lines(String.raw`#entry main
#target std
#import "alloc/encoding/json" as *
#import "alloc/string/builder" as *
#import "core/result" as *
#import "std/stdio" as *
fn main %impure fn void i32 \void:
    let s ${literal(sample)}
    s |> quote |> println
    s |> escape |> println
    let obj:
        json_object_new |> unwrap_ok
        |> push (json_member s (json_string s)) |> unwrap_ok
        |> finish |> unwrap_ok
        |> json_object
    let arr:
        json_array_new |> unwrap_ok
        |> push obj |> unwrap_ok
        |> push (json_string "") |> unwrap_ok
        |> finish |> unwrap_ok
        |> json_array
    arr |> serialize |> unwrap_ok |> println
    string_builder_empty |> quote s |> sb_build |> println
    0
`);
    assert.equal(output.length, 4);
    assert.equal(JSON.parse(output[0]), sample);
    assert.equal(JSON.parse('"' + output[1] + '"'), sample);
    assert.deepEqual(JSON.parse(output[2]), [{ [sample]: sample }, ""]);
    assert.equal(output[3], output[0]);
});

test("nm は本文、ルビ、数式、コードブロックを同じ規則で JSON に変換する", () => {
    const info = 'nepl\u0001"𠮷';
    const code = 'あ\u0000e\u0301\u001b\u001f\\';
    const source = "```" + info + "\r\n" + code + "\r\n```\n";
    const output = lines(String.raw`#entry main
#target std
#import "nm/parser" as *
#import "nm/parser/json_inline" as inline
#import "std/stdio" as *
fn main %impure fn void i32 \void:
    ${literal(sample)} |> inline::nm_inline_to_json |> println
    ${literal("[𠮷\0/よし\u001f]$あ\u0001$")} |> inline::nm_inline_to_json |> println
    ${literal(source)} |> parse_markdown |> document_to_json |> println
    0
`);
    assert.equal(output.length, 3);
    assert.deepEqual(JSON.parse(output[0]), [{ t: "text", s: sample }]);
    assert.deepEqual(JSON.parse(output[1]), [
        { t: "ruby", base: "𠮷\0", ruby: "よし\u001f" }, { t: "math", s: "$あ\u0001$" },
    ]);
    assert.deepEqual(JSON.parse(output[2]), { t: "doc", nodes: [{ t: "code", info, code: code + "\n" }] });
});

test("診断の本文、ラベル、補足とテスト結果の引用符を独立に復号できる", () => {
    const output = lines(String.raw`#entry main
#target std
#import "neplg2/cli/reporter/render/single" as *
#import "core/result" as *
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/infra/span" as *
#import "std/stdio" as *
#import "std/test" as *
fn main %impure fn void i32 \void:
    let text ${literal(sample)}
    let span source_span_new_unchecked 1 10 15
    let label selfhost_diag_label_new span text
    let diag:
        selfhost_diag_error SelfhostDiagnosticCode::Parser SelfhostParserDiagnosticCode::TokenIndex text
        |> selfhost_diag_with_primary_label label
        |> selfhost_diag_with_note text
    &diag |> render_json |> unwrap_ok |> println
    test_report_new text
    |> test_report_push assert_str_eq text text text
    |> test_report_print_stdout
    |> test_report_exit_code
`);
    assert.equal(output.length, 3);
    const diagnostic = JSON.parse(output[0]);
    assert.equal(diagnostic.message, sample);
    assert.equal(diagnostic.primary_label.message, sample);
    assert.equal(diagnostic.note, sample);
    const q = JSON.stringify(sample);
    assert.equal(output[1], 'test_report name=' + q + ' count=1 failed=0');
    assert.equal(output[2], 'assertion index=0 status=ok kind=str_eq label=' + q +
        ' expected=' + q + ' actual=' + q + ' message=""');
});

test("HTML の本文、ルビ、数式、コードブロックの属性をエスケープする", () => {
    const text = 'あ𠮷e\u0301<&>"\'';
    const escaped = 'あ𠮷e\u0301&lt;&amp;&gt;&quot;&#39;';
    const input = "```" + text + "\n" + text + "\n```\n";
    const output = lines(String.raw`#entry main
#target std
#import "nm/html_escape" as html
#import "nm/html_inline" as inline
#import "nm/html_gen" as render
#import "std/stdio" as *
fn main %impure fn void i32 \void:
    ${literal(text)} |> html::escape |> println
    ${literal(text + "[漢&/かん<]$x<y&z$")} |> inline::nm_inline_to_html |> println
    ${literal(input)} |> render::nm_render_source_html |> println
    0
`);
    assert.deepEqual(output, [
        escaped,
        escaped + '<ruby class="nm-ruby"><rb>漢&amp;</rb><rt>かん&lt;</rt></ruby>$x&lt;y&amp;z$',
        '<pre><code class="language-' + escaped + '">' + escaped,
        '</code></pre>',
    ]);
});

"use strict";

const assert = require("node:assert/strict");

function expect(text, tokens, pairs) {
    let end = 0;
    for (const token of tokens) {
        assert.ok(token.startIndex >= end && token.endIndex > token.startIndex && token.endIndex <= text.length);
        assert.doesNotMatch(text.slice(token.startIndex, token.endIndex), /[\r\n]/);
        end = token.endIndex;
    }
    let from = 0;
    for (const [part, type] of pairs) {
        const start = text.indexOf(part, from);
        assert.notEqual(start, -1, part);
        from = start + part.length;
        const found = tokens.find(t => t.startIndex <= start && t.endIndex >= from);
        assert.equal(found?.type, type, part);
    }
}

// コンパイラは文書行に対して DocComment と行全体の意味分類を返す。
// UTF-8 の位置を使い、表示用の UTF-16 位置への変換後も原文の範囲と照合する。
function classified(text, bridge) {
    const tokens = [];
    const token_classifications = [];
    for (const match of text.matchAll(/^[ \t]*(\/\/(?::|\/(?!\/))[^\r\n]*)/gm)) {
        const start = Buffer.byteLength(text.slice(0, match.index + match[0].length - match[1].length));
        token_classifications.push({ token_index: tokens.length, category: "comment", role: "doc_comment" });
        tokens.push({ kind: "DocComment", span: { start, end: start + Buffer.byteLength(match[1]) } });
    }
    const lexical = bridge.previewTokens(text);
    const payload = bridge.buildEditorUpdatePayloadFromAnalysis(text, {
        lex: { tokens }, semantics: { token_classifications },
    });
    const rendered = bridge.overlayTokens(bridge.overlayTokens(lexical, payload.tokens), payload.semanticHighlightTokens);
    assert.deepEqual(rendered, lexical);
    assert.deepEqual(payload.tokens, lexical);
    return lexical;
}

module.exports = function checkDocumentation(bridge) {
    const sample = [
        "//: neplg2:test[nm_help, normalize_newlines]",
        "//: [目的/もくてき]: help オプション",
        '//: argv: ["--help"]',
        "//: stdout: mlstr:",
        "//:     ##: 𠮷 nm [--ast|--html]",
        "//:     ##:",
        "//:     ##: [文字/もじ] `code` //:",
        "//:",
        "//: nm: Neknaj Markdown",
        "//: - `std/env/cliarg` と `read_all` を使う。",
        "/// # 日本語の見出し",
        "/// **強調** と [仕様](manual.n.md) を参照する。",
        "/// neplg2:example tests/main.n.md#demo",
        "/// ret: -42",
        "  //: `[記号/きごう]` と $[式/しき]$ と [値/あたい]",
        "  //: [[値/あたい]の仕様](docs/value(quoted).n.md) と {[文字/もじ]/letter}",
        "  //: \\[説明/せつめい] [記号\\/入力/きごう]",
        "  //: [途/とちゅう",
    ].join("\r\n");
    expect(sample, classified(sample, bridge), [
        ["//:", "doc-marker"], ["neplg2:test", "doc-key"], ["nm_help", "doc-option"],
        ["normalize_newlines", "doc-option"], ["目的", "doc-key"], ["もくてき", "doc-ruby"],
        ["help オプション", "comment"], ["argv", "doc-key"], ['"--help"', "doc-string"],
        ["stdout", "doc-key"], ["mlstr", "doc-key"], ["##:", "doc-marker"],
        ["𠮷 nm [--ast|--html]", "doc-string"], ["##:", "doc-marker"],
        ["[文字/もじ] `code` //:", "doc-string"], ["nm", "doc-key"], ["Neknaj Markdown", "comment"],
        ["-", "doc-list"], ["std/env/cliarg", "doc-code"], ["read_all", "doc-code"],
        ["///", "doc-marker"], ["日本語の見出し", "doc-heading"], ["強調", "doc-heading"],
        ["manual.n.md", "doc-link"], ["neplg2:example", "doc-key"], ["tests/main.n.md#demo", "doc-link"],
        ["-42", "doc-number"], ["[記号/きごう]", "doc-code"], ["[式/しき]", "doc-code"],
        ["あたい", "doc-ruby"], ["値", "doc-link"], ["あたい", "doc-ruby"], ["の仕様", "doc-link"],
        ["docs/value(quoted).n.md", "doc-link"], ["もじ", "doc-ruby"], ["letter", "doc-ruby"],
        ["[説明/せつめい]", "comment"], ["記号\\/入力", "comment"], ["きごう", "doc-ruby"], ["[途/とちゅう", "comment"],
    ]);

    const code = [
        "  //: ```neplg2",
        "  //:| #entry main",
        "  ///| #target core",
        '  //: fn main %fn void i32 \\void: 7 // 末尾',
        "  //: ```",
        "  //: ````text",
        "  //: ```neplg2",
        "  //: [例/れい]",
        "  //: ```",
        "  //: ````",
        "  //: [後/あと]",
    ].join("\n");
    expect(code, classified(code, bridge), [
        ["```", "doc-marker"], ["neplg2", "doc-option"], ["//:|", "doc-marker"], ["#entry", "doc-keyword"],
        ["///|", "doc-marker"], ["#target", "doc-keyword"], ["fn", "doc-keyword"], ["main", "doc-function"],
        ["i32", "doc-type"], ["7", "doc-number"], ["// 末尾", "comment"], ["```neplg2", "doc-code"],
        ["[例/れい]", "doc-code"], ["あと", "doc-ruby"],
    ]);

    const separated = ["//: ```neplg2", "", "//// 区切り", "//: let x 5", "  //: [別/べつ]"].join("\r\n");
    expect(separated, bridge.previewTokens(separated), [
        ["//// 区切り", "comment"], ["let", "doc-keyword"], ["5", "doc-number"], ["べつ", "doc-ruby"],
    ]);

    const mixed = [
        'let s "//: neplg2:test" // [値/あたい]',
        "let text mlstr:",
        "    ##: //: [文字/もじ]",
        "//// [注/ちゅう]",
        "fn main %fn void i32 \\void: 0 //: [値/あたい]",
    ].join("\n");
    expect(mixed, bridge.previewTokens(mixed), [
        ['"//: neplg2:test"', "literal-string"], ["// [値/あたい]", "comment"],
        ["##: //: [文字/もじ]", "literal-string"], ["//// [注/ちゅう]", "comment"],
        ["main", "function"], ["//:", "doc-marker"], ["あたい", "doc-ruby"],
    ]);

    const source = ["let a 1", code, "let b 2", "//: ~~~neplg2", "//: let x 4", "//: ~~~", "let c 3"].join("\r\n");
    const initial = bridge.previewTokens(source);
    for (const [before, after] of [
        ["```neplg2", "```text"], ["```neplg2", ""], ["```neplg2", "```"],
        ["  //: ```\n", ""], ["  //: ````text", "  //: ```neplg2"],
        ["  ///| #target", "\n  ///| #target"], ["  //: fn", "  // fn"], ["  //: fn", "  //: 𠮷 fn"],
        ["let a 1", "let a 1 //: ```text"], ["let b 2\r\n", ""], ["//: ~~~neplg2\r\n", ""], ["//: let x", "//: ~~~\r\n//: let x"],
    ]) {
        const next = source.replace(before, after);
        assert.notEqual(next, source);
        const changed = bridge.previewTokens(next, source, initial);
        assert.deepEqual(changed, bridge.previewTokens(next), before);
        assert.deepEqual(bridge.previewTokens(source, next, changed), initial, after);
    }
    const edited = bridge.previewTokens(source.replace("7", "8"), source, initial);
    assert.equal(edited[0], initial[0]);
    assert.equal(edited.at(-1), initial.at(-1));
};

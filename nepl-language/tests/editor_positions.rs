//! LSP の UTF-16 列と、ソースの UTF-8 バイト位置の対応。

use nepl_language::{analyze_lex, analyze_semantics, TextPosition, TextRange};

#[test]
fn token_and_expression_ranges_agree_after_non_bmp_text_and_crlf() {
    let line = format!("    select_number \"{}\" ", "あ🦀".repeat(31));
    let text = format!(
        "#no_prelude\r\nfn select_number %fn str fn i32 i32 \\_\\n: n\r\nfn main %fn void i32 \\void:\r\n{line}41\r\n"
    );
    let byte = text.find("41").unwrap() as u32;
    let column = line.encode_utf16().count();
    let expected = TextRange {
        file_id: 0,
        path: None,
        start: TextPosition { byte, line: 3, column },
        end: TextPosition { byte: byte + 2, line: 3, column: column + 2 },
    };
    let lex = analyze_lex(&text);
    assert!(lex.ok, "{:?}", lex.diagnostics);
    let token = lex.tokens.iter().position(|t| t.range.start.byte == byte).unwrap();
    assert_eq!(lex.tokens[token].range, expected);

    let semantic = analyze_semantics(&text);
    assert!(semantic.ok, "{:?}", semantic.diagnostics);
    assert_eq!(semantic.tokens[token].range, expected);
    let hint = semantic.token_semantics.iter().find(|item| item.token_index == token).unwrap();
    assert_eq!(hint.expr_span.as_ref(), Some(&expected));
    assert_eq!(hint.arg_span.as_ref(), Some(&expected));
    let end = semantic.tokens.last().unwrap();
    assert_eq!(end.range.start.line, 4);
    assert_eq!(end.range.start.column, 0);
    assert_eq!(end.range.start.byte as usize, text.len());
}

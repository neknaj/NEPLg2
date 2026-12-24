use nepl_core::diagnostic_codes::{DiagnosticCode, LexerDiagnosticCode};
use nepl_core::lexer;
use nepl_core::span::FileId;

#[test]
fn lexer_reports_dedent_to_unknown_indent_without_panic() {
    let source = concat!(
        "#indent 4\n",
        "fn main %fn void i32 \\void:\n",
        "    if true:\n",
        "        then:\n",
        "            1\n",
        "       else:\n",
        "            0\n",
    );

    let lexed = lexer::lex(FileId(0), source);

    assert!(
        lexed.diagnostics.iter().any(|diagnostic| diagnostic.code
            == DiagnosticCode::Lexer(LexerDiagnosticCode::IndentLevelMismatch)),
        "expected indent mismatch diagnostic, got {:?}",
        lexed.diagnostics,
    );
}

#[test]
fn invalid_escape_consumes_one_unicode_scalar_and_resumes_at_the_next_character() {
    for ch in ['q', 'é', 'あ', '🦀'] {
        let source = format!("\"前\\{ch}後\" \"次\"");
        let lexed = lexer::lex(FileId(0), &source);
        assert_eq!(lexed.diagnostics.len(), 1, "{ch:?}");
        let diagnostic = &lexed.diagnostics[0];
        assert_eq!(
            diagnostic.code,
            DiagnosticCode::Lexer(LexerDiagnosticCode::StringInvalidEscape)
        );
        let span = diagnostic.primary.span;
        assert_eq!(
            &source[span.start as usize..span.end as usize],
            format!("\\{ch}")
        );
        assert_eq!(
            lexed.tokens[0].kind,
            lexer::TokenKind::StringLiteral(format!("前{ch}後"))
        );
        assert_eq!(
            lexed.tokens[1].kind,
            lexer::TokenKind::StringLiteral("次".into())
        );
    }
}

#[test]
fn hex_escape_reads_only_two_ascii_digits() {
    let source = r#""\x41あ\n\x4🚀\x""#;
    let lexed = lexer::lex(FileId(0), source);
    assert_eq!(
        lexed.tokens[0].kind,
        lexer::TokenKind::StringLiteral("Aあ\nx4🚀x".into())
    );
    assert_eq!(lexed.diagnostics.len(), 2);
    for diagnostic in lexed.diagnostics {
        assert_eq!(
            diagnostic.code,
            DiagnosticCode::Lexer(LexerDiagnosticCode::StringInvalidEscape)
        );
        let span = diagnostic.primary.span;
        assert_eq!(&source[span.start as usize..span.end as usize], r"\x");
    }
}

#[test]
fn mlstr_preserves_comment_markers_and_whitespace_across_lines() {
    let source = concat!(
        "mlstr: // ordinary comment\r\n",
        "    ##: https://example.org/a  \r\n",
        "    ##: //: 本文\r\n",
        "    ##:  /// raw\\n\t\r\n",
        "    ##:\r\n",
        "\"next\" // ignored",
    );
    let lexed = lexer::lex(FileId(0), source);
    assert!(lexed.diagnostics.is_empty(), "{:?}", lexed.diagnostics);
    let lines: Vec<_> = lexed
        .tokens
        .iter()
        .filter_map(|token| match &token.kind {
            lexer::TokenKind::MlstrLine(text) => Some(text.as_str()),
            lexer::TokenKind::DocComment(_) => panic!("unexpected doc comment"),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines,
        ["https://example.org/a  ", "//: 本文", " /// raw\\n\t", ""]
    );
    assert!(lexed.tokens.iter().any(|token| matches!(
        &token.kind,
        lexer::TokenKind::StringLiteral(value) if value == "next"
    )));
}

#[test]
fn cache_key_distinguishes_mlstr_content_after_double_slash() {
    use nepl_core::source_cache_key::compiled_source_cache_key_part as key;

    assert_ne!(
        key("mlstr:\n    ##: https://one"),
        key("mlstr:\n    ##: https://two")
    );
    assert_eq!(key("1 // one"), key("1 // two"));
}

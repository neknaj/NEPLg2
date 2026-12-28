use nepl_core::diagnostic_codes::{DiagnosticCode, LexerDiagnosticCode};
use nepl_core::lexer;
use nepl_core::span::FileId;

#[test]
fn a_quote_inside_a_character_does_not_hide_the_following_line_comment() {
    for (literal, expected) in [
        (r#"'"'"#, '"'),
        (r#"'\"'"#, '"'),
        (r"'\''", '\''),
        ("'雪'", '雪'),
        ("'/'", '/'),
    ] {
        let source = format!(r#"{literal} "字'//" // 末尾の注釈 (ignored)"#);
        let lexed = lexer::lex(FileId(0), &source);
        assert!(lexed.diagnostics.is_empty(), "{source}: {:?}", lexed.diagnostics);
        assert_eq!(lexed.tokens[0].kind, lexer::TokenKind::CharLiteral(expected as u32));
        assert_eq!(lexed.tokens[1].kind, lexer::TokenKind::StringLiteral("字'//".into()));
        assert!(lexed.tokens.iter().skip(2).all(|token| matches!(
            token.kind,
            lexer::TokenKind::Newline | lexer::TokenKind::Eof
        )), "{source}: {:?}", lexed.tokens);
    }
}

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
fn invalid_character_escapes_end_on_a_scalar_boundary_and_preserve_the_next_token() {
    for ch in ['é', 'あ', '🦀'] {
        for prefix in [r"\", r"\x", r"\x4", r"\u{"] {
            let spelling = format!("{prefix}{ch}");
            let source = format!("\"前\" '{spelling}' \"次\"");
            let lexed = lexer::lex(FileId(3), &source);
            assert_eq!(lexed.diagnostics.len(), 1, "{source}");
            let diagnostic = &lexed.diagnostics[0];
            assert_eq!(
                diagnostic.code,
                DiagnosticCode::Lexer(LexerDiagnosticCode::CharInvalid)
            );
            let span = diagnostic.primary.span;
            let range = span.start as usize..span.end as usize;
            assert_eq!(source.get(range), Some(spelling.as_str()), "{source}");
            assert_eq!(
                lexed.tokens[1].kind,
                lexer::TokenKind::StringLiteral("次".into())
            );
        }
    }
}

#[test]
fn excess_character_and_unrecognized_symbol_each_mark_one_scalar() {
    for source in ["'aあ' 0", "'a🦀' 0", "🦀 0", "あ 0"] {
        let lexed = lexer::lex(FileId(0), source);
        assert_eq!(lexed.diagnostics.len(), 1, "{source}");
        let span = lexed.diagnostics[0].primary.span;
        let range = span.start as usize..span.end as usize;
        let expected = if source.contains('あ') {
            "あ"
        } else {
            "🦀"
        };
        assert_eq!(source.get(range), Some(expected), "{source}");
        assert_eq!(
            lexed.tokens[0].kind,
            lexer::TokenKind::IntLiteral("0".into())
        );
    }
}

#[test]
fn truncated_escapes_never_report_past_eof() {
    for source in [
        "'",
        "'\\",
        "'\\x",
        "'\\x0",
        "'\\u{",
        "'\\u{é",
        "\"\\",
        "\"前\\🦀",
    ] {
        let lexed = lexer::lex(FileId(0), source);
        assert!(!lexed.diagnostics.is_empty(), "{source}");
        for d in lexed.diagnostics {
            let span = d.primary.span;
            assert!(
                source.get(span.start as usize..span.end as usize).is_some(),
                "{source} {span:?}"
            );
        }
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
fn directives_span_original_source_including_the_hash_and_public_prefix() {
    let cases = [
        "#indent 4",
        "#target core",
        "#if[target=core]",
        "#if[profile=debug]",
        "#capability 日本",
        "#prelude \"std/prelude\"",
        "#no_prelude",
        "#include \"日本\"",
        "#use \"std/prelude\"",
        "#test",
        "#wasm:",
        "#llvmir:",
        "pub    #import  \"日本\" as *",
        "pub  #extern \"env\" \"write\" fn write %fn i32 unit",
    ];
    for directive in cases {
        let source = format!("//: 文書\r\n{directive}  // 説明\r\n");
        let lexed = lexer::lex(FileId(0), &source);
        assert!(
            lexed.diagnostics.is_empty(),
            "{directive}: {:?}",
            lexed.diagnostics
        );
        let span = lexed.tokens[2].span;
        assert_eq!(
            source.get(span.start as usize..span.end as usize),
            Some(directive),
            "{directive}: {span:?}"
        );
    }
}

#[test]
fn directive_diagnostics_and_newlines_stay_on_physical_line_boundaries() {
    let source = "//: 本文\r\n    #不明\r\n#entry   関数  // コメント";
    let lexed = lexer::lex(FileId(0), source);
    let diagnostic = lexed
        .diagnostics
        .iter()
        .find(|d| d.code == DiagnosticCode::Lexer(LexerDiagnosticCode::DirectiveUnknown))
        .unwrap();
    let span = diagnostic.primary.span;
    assert_eq!(
        source.get(span.start as usize..span.end as usize),
        Some("#不明")
    );
    let mut newlines = Vec::new();
    let mut entry = None;
    for token in lexed.tokens {
        let start = token.span.start as usize;
        let end = token.span.end as usize;
        match token.kind {
            lexer::TokenKind::Newline => {
                assert_eq!(start, end);
                newlines.push(start);
            }
            lexer::TokenKind::DirEntry(_) => entry = source.get(start..end),
            _ => {}
        }
    }
    assert_eq!(entry, Some("関数"));
    assert_eq!(
        newlines,
        [
            source.find('\r').unwrap(),
            source.rfind('\r').unwrap(),
            source.len()
        ]
    );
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

#[test]
fn base_prefixed_integer_preserves_invalid_digits_and_the_next_argument() {
    for token in [
        "0b10", "0B01", "0o12", "0O77", "0XAf", "0x10", "0b102", "0o9", "0xG", "0b", "0x1_0",
    ] {
        let source = format!("\"前\" -{token} 23");
        let lexed = lexer::lex(FileId(3), &source);
        assert!(lexed.diagnostics.is_empty(), "{source}");
        let int = &lexed.tokens[2];
        assert_eq!(int.kind, lexer::TokenKind::IntLiteral(token.to_string()));
        assert_eq!(
            &source[int.span.start as usize..int.span.end as usize],
            token
        );
        assert_eq!(
            lexed.tokens[3].kind,
            lexer::TokenKind::IntLiteral("23".into())
        );
    }
}

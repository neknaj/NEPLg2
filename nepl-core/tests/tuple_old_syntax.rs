use nepl_core::diagnostic_codes::{DiagnosticCode, ParserDiagnosticCode};
use nepl_core::span::FileId;
use nepl_core::{lexer, parser};

#[test]
fn tuple_parentheses_are_rejected_at_the_first_delimiter() {
    for invalid in [
        "take (1, true)",
        "let t (3, true)",
        "let t %(i32, bool) Tuple:\n        1\n        true",
    ] {
        let src = format!(
            r"#entry main
#target core
#no_prelude
fn take <.T> %fn .T i32 \_: 7
fn main %fn void i32 \void:
    {invalid}
"
        );
        let file = FileId(0);
        let parsed = parser::parse_tokens(file, lexer::lex(file, &src));
        assert!(parsed.module.is_none());
        let [diag] = parsed.diagnostics.as_slice() else {
            panic!("{invalid}: {:?}", parsed.diagnostics);
        };
        assert_eq!(
            diag.code,
            DiagnosticCode::Parser(ParserDiagnosticCode::ParenthesesNotAllowed)
        );
        let span = diag.primary.span;
        assert_eq!(span.start as usize, src.find('(').unwrap());
        assert_eq!(span.end, span.start + 1);
    }
}

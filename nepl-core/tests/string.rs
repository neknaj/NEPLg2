//! 「文字列・バイト列」の仕様に従い、str の値とバッファの所有権を検査する。

mod harness;
use harness::{compile_src, run_main_i32};
use nepl_core::diagnostic::Severity;
use nepl_core::error::CoreError;
use nepl_core::lexer::{self, TokenKind};
use nepl_core::loader::{Loader, LoaderError};
use nepl_core::span::FileId;
use nepl_core::{compile_module_with_source_map, CompileOptions, CompileTarget};
use std::path::PathBuf;

fn error_codes(src: &str) -> Vec<&'static str> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../stdlib");
    let mut loader = Loader::new(root);
    let error = match loader.load_inline("test.nepl".into(), src.into()) {
        Ok(loaded) => compile_module_with_source_map(
            loaded.module,
            Some(&loaded.source_map),
            CompileOptions {
                target: Some(CompileTarget::Wasm),
                ..Default::default()
            },
        )
        .expect_err("expected compilation to fail"),
        Err(LoaderError::Core(err)) => err,
        Err(err) => panic!("unexpected loader error: {err:?}"),
    };
    let CoreError::Diagnostics(diagnostics) = error else {
        panic!("expected diagnostics, got {error:?}");
    };
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.as_str())
        .collect()
}

fn check_text(body: &str) {
    let src = format!(
        r#"#entry main
#target core
#import "core/str" as *
#import "core/math" as *
fn main %fn void i32 \void:
{body}
"#
    );
    assert_eq!(run_main_i32(&src), 1, "{src}");
}

#[test]
fn wasm_data_only_contains_literals_used_by_emitted_code() {
    let program = |extra: &str| format!(
        r#"#entry main
#target core
#no_prelude
#import "core/str" as *
{extra}
fn identity <.T> %fn .T .T \x: x
fn choose %fn bool str \flag:
    if flag identity "表示" "ASCII"
fn apply %fn fn bool str str \f: f true
fn main %fn void i32 \void:
    len apply @choose
"#
    );
    let extra = r#"fn arm %fn void str \void: ".ARM.attributes"
fn riscv %fn void str \void: "rv32i""#;
    let src = program(extra);
    let wasm = compile_src(&src);
    let mut data = Vec::new();
    for item in wasmparser::Parser::new(0).parse_all(&wasm) {
        if let wasmparser::Payload::DataSection(segments) = item.unwrap() {
            for segment in segments {
                let bytes = segment.unwrap().data;
                if bytes.len() > 4 {
                    data.push(&bytes[4..]);
                }
            }
        }
    }
    data.sort();
    assert_eq!(data, ["ASCII".as_bytes(), "表示".as_bytes()]);
    assert_eq!(wasm, compile_src(&program("")));
    assert_eq!(run_main_i32(&src), 6);
}

#[test]
fn test_string_literal_keeps_double_slash() {
    let src = r#"
#entry main
fn main %fn void unit \void:
    let path %str "a/./b//c";
    let url %str "https://example.test/a"; // line comment outside the string
    unit
"#;
    let lexed = lexer::lex(FileId(0), src);
    assert!(
        lexed
            .diagnostics
            .iter()
            .all(|d| !matches!(d.severity, Severity::Error)),
        "unexpected lexer errors: {:?}",
        lexed.diagnostics
    );
    let strings: Vec<&str> = lexed
        .tokens
        .iter()
        .filter_map(|token| match &token.kind {
            TokenKind::StringLiteral(value) => Some(value.as_str()),
            _ => None,
        })
        .collect();
    assert!(strings.contains(&"a/./b//c"), "strings={strings:?}");
    assert!(
        strings.contains(&"https://example.test/a"),
        "strings={strings:?}"
    );
    compile_src(src);
}

#[test]
fn test_string_literal_single_line_type() {
    check_text(
        r#"    let a %str "hello\nworld!"
    if eq len a 12 1 0"#,
    );
}

#[test]
fn test_mlstr_line_separator() {
    check_text(
        r#"    let text %str mlstr:
        ##: hello
        ##: world!
    if eq text "hello\nworld!" 1 0"#,
    );
}

#[test]
fn test_mlstr_raw_no_escape() {
    check_text(
        r#"    let raw %str mlstr:
        ##: \n\\
        ##: \t//a
    if eq raw "\\n\\\\\n\\t//a" 1 0"#,
    );
}

#[test]
fn test_single_line_with_escapes() {
    check_text(
        r#"    let escaped %str "hello\nworld!\ttab"
    if eq escaped "hello\x0aworld!\x09tab" 1 0"#,
    );
}

#[test]
fn test_str_copy_after_binding() {
    check_text(
        r#"    let a %str "a\x00b"
    let b %str a
    if and eq a b ne b "a" 1 0"#,
    );
}

#[test]
fn test_mlstr_empty_lines() {
    check_text(
        r#"    let text %str mlstr:
        ##: line1

        ##: line3
    if eq text "line1\nline3" 1 0"#,
    );
}

#[test]
fn test_mlstr_explicit_blank_line() {
    check_text(
        r#"    let text %str mlstr:
        ##: line1
        ##:
        ##: line3
    if eq text "line1\n\nline3" 1 0"#,
    );
}

#[test]
fn test_mlstr_missing_prefix() {
    let src = r#"#entry main
#target core
fn main %fn void unit \void:
    let s %str mlstr:
        ##: line1
        line2 without prefix
    unit
"#;
    assert_eq!(error_codes(src), ["parser.token.unexpected"]);
}

#[test]
fn test_mlstr_trailing_whitespace() {
    let body = "    let text %str mlstr:\n        ##: line1   \n        ##: line2\n    if eq text \"line1   \\nline2\" 1 0";
    check_text(body);
}

#[test]
fn test_string_concatenation() {
    let src = r#"#entry main
#target core
#import "core/str" as *
#import "alloc/string/concat" as *
fn main %fn void i32 \void:
    let a "こんにちは"
    let result %str a |> concat "世界"
    if eq result "こんにちは世界" 1 0
"#;
    assert_eq!(run_main_i32(src), 1);
}

#[test]
fn test_string_literal_unicode() {
    check_text(
        r#"    let japanese %str "こんにちは世界"
    let emoji %str "👋🌍"
    if and eq len japanese 21 eq len emoji 8 1 0"#,
    );
}

#[test]
fn test_mlstr_unicode() {
    check_text(
        r#"    let text %str mlstr:
        ##: こんにちは
        ##: 世界
    if eq text "こんにちは\n世界" 1 0"#,
    );
}

#[test]
fn test_str_comparison() {
    check_text(
        r#"    let a "hello"
    let b "hello"
    if and eq a b ne a "hellO" 1 0"#,
    );
}

#[test]
fn test_str_operations() {
    check_text(
        r#"    let s "hello world"
    let prefix s |> starts_with "hello"
    let suffix s |> ends_with "world"
    if and prefix suffix 1 0"#,
    );
}

#[test]
fn test_string_builder() {
    let src = r#"#entry main
#target core
#import "core/str" as *
#import "alloc/string/builder" as *
fn main %fn void i32 \void:
    let text %str:
        string_builder_empty
        |> sb_append "hello"
        |> sb_append " "
        |> sb_append "world"
        |> sb_build
    if eq text "hello world" 1 0
"#;
    assert_eq!(run_main_i32(src), 1);
}

#[test]
fn decimal_append_consumes_the_input_builder() {
    for append in ["sb_append input 65", "unwrap_ok sb_append_result input 65"] {
        let src = format!(
            r#"#entry main
#target core
#import "alloc/string/builder" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let input string_builder_empty |> sb_append "n="
    let next {append}
    string_builder_free next
    string_builder_free input
    0
"#
        );
        assert_eq!(error_codes(&src), ["resource.cell.moved"], "{append}");
    }
}

#[test]
fn builder_is_consumed_when_finalized() {
    let src = r#"#entry main
#target core
#import "alloc/string/builder" as *
#import "core/str" as *
fn main %fn void i32 \void:
    let buf string_builder_empty |> sb_append "x"
    let text buf |> sb_build
    len sb_build buf
"#;
    assert_eq!(error_codes(src), ["resource.cell.moved"]);
}

#[test]
fn text_outlives_its_source_buffer() {
    let src = r#"#entry main
#target core
#import "core/str" as *
#import "core/result" as *
#import "alloc/io/bytebuf" as *
fn main %fn void i32 \void:
    let bytes unwrap_ok from_str "aあb"
    let text &bytes |> from_utf8 1 4 |> unwrap_ok
    free bytes
    if eq text "あ" 1 0
"#;
    assert_eq!(run_main_i32(src), 1);
}

#[test]
fn byte_buffer_can_be_moved_and_consumed_once() {
    let src = r#"#entry main
#target core
#import "core/result" as *
#import "core/str" as *
#import "alloc/io/bytebuf" as *
fn main %fn void i32 \void:
    let bytes unwrap_ok from_str "a\x00b"
    let moved bytes
    let text moved |> from_utf8 |> unwrap_ok
    if eq text "a\x00b" 1 0
"#;
    assert_eq!(run_main_i32(src), 1);
}

#[test]
fn byte_buffer_cannot_be_borrowed_after_a_move() {
    let src = r#"#entry main
#target core
#import "core/result" as *
#import "alloc/io/bytebuf" as *
fn main %fn void i32 \void:
    let buf unwrap_ok from_str "あ"
    let moved buf
    let n len &buf
    free moved
    n
"#;
    assert_eq!(error_codes(src).first(), Some(&"resource.cell.moved"));
}

#[test]
fn annotation_failure_preserves_the_declared_type_for_later_uses() {
    let src = r#"#entry main
#target core
fn main %fn void i32 \void:
    let p %i32 "not a pointer"
    p
"#;
    assert_eq!(error_codes(src), ["type.annotation.mismatch"]);
}

#[test]
fn return_failure_is_reported_at_the_block_result() {
    let src = r#"#entry main
#target core
fn main %fn void i32 \void:
    "not a pointer"
"#;
    assert_eq!(error_codes(src), ["type.return.mismatch"]);
}

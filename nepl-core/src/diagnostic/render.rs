//! Shared terminal and web compiler output. Source offsets remain UTF-8 bytes.

use alloc::string::String;
use core::fmt::Write;
use unicode_width::UnicodeWidthStr;

use super::{Diagnostic, Severity};
use crate::source_map::SourceMap;
use crate::span::Span;

#[derive(Clone, Copy)]
pub enum DiagnosticStyle {
    Plain,
    Ansi,
}

struct Location<'a> {
    path: &'a str,
    line: usize,
    column: usize,
    text: Option<&'a str>,
    start: usize,
    end: usize,
    lines: usize,
}

fn boundary(line: &str, offset: usize) -> usize {
    let mut index = offset.min(line.len());
    while !line.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn location(map: &SourceMap, span: Span) -> Location<'_> {
    let path = map.path(span.file_id).map_or("<unknown>", |p| p.as_str());
    let position = map.line_col(span.file_id, span.start);
    let (line, byte_column) = position.unwrap_or_default();
    // 改行直後の空の範囲にもカーソルを表示できるよう、対象行の先頭から借用する。
    let text = position.and_then(|_| {
        map.get(span.file_id)?
            .get(span.start as usize - byte_column..)
    });
    let source = text.unwrap_or_default();
    let start = boundary(source, byte_column);
    let end = boundary(source, byte_column.saturating_add(span.len() as usize));
    // 範囲の終端は含まない。次の行の先頭で終わる場合にその行を強調しない。
    let lines = source[..end].split_inclusive('\n').count().max(1);
    Location {
        path,
        line: line + 1,
        column: source[..start].chars().count() + 1,
        text,
        start,
        end,
        lines,
    }
}

/// Render a single diagnostic. Terminal markers use display cells, while
/// line and column numbers count lines and Unicode scalar values from one.
pub fn render_diagnostic(d: &Diagnostic, map: &SourceMap, style: DiagnosticStyle) -> String {
    let (reset, bold, blue, red, yellow) = match style {
        DiagnosticStyle::Plain => ("", "", "", "", ""),
        DiagnosticStyle::Ansi => ("\x1b[0m", "\x1b[1m", "\x1b[34m", "\x1b[31m", "\x1b[33m"),
    };
    let (severity, color) = match d.severity {
        Severity::Error => ("error", red),
        Severity::Warning => ("warning", yellow),
    };
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{color}{bold}{severity}[{}]{reset}: {bold}{}{reset}",
        d.code.as_str(),
        d.message,
    );
    let loc = location(map, d.primary.span);
    let _ = writeln!(
        out,
        " {blue}-->{reset} {}:{}:{}",
        loc.path, loc.line, loc.column
    );
    let render_source = |out: &mut String, loc: &Location<'_>, label: Option<&str>| {
        let Some(text) = loc.text else { return };
        let last = loc.line + loc.lines - 1;
        let gutter = 4.max(last.ilog10() as usize + 1);
        let mut offset = 0usize;
        for (index, raw) in text.split('\n').take(loc.lines).enumerate() {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            let start = loc.start.saturating_sub(offset).min(line.len());
            let end = loc.end.saturating_sub(offset).min(line.len());
            offset += raw.len() + 1;
            if loc.lines > 5 && index >= 2 && index + 2 < loc.lines {
                if index == 2 {
                    let _ = writeln!(out, "  {blue}{:>gutter$} |{reset}", "...");
                }
                continue;
            }
            let source = line.replace('\t', "    ");
            let prefix = line[..start].replace('\t', "    ");
            let selected = line[start..end].replace('\t', "    ");
            let _ = writeln!(
                out,
                "  {blue}{:>gutter$} |{reset} {source}",
                loc.line + index
            );
            let _ = write!(
                out,
                "  {:gutter$} {blue}|{reset} {}{color}{bold}{}{reset}",
                "",
                " ".repeat(prefix.width()),
                "^".repeat(selected.width().max(1)),
            );
            if index == 0 {
                if let Some(label) = label {
                    let _ = write!(out, " {label}");
                }
            }
            out.push('\n');
        }
    };
    render_source(&mut out, &loc, d.primary.message.as_deref());
    for label in &d.secondary {
        let loc = location(map, label.span);
        let _ = writeln!(
            out,
            " {blue}note:{reset} {}:{}:{}: {}",
            loc.path,
            loc.line,
            loc.column,
            label.message.as_deref().unwrap_or_default(),
        );
        if loc.lines > 1 {
            render_source(&mut out, &loc, None);
        }
    }
    for note in &d.notes {
        let _ = writeln!(out, " {blue}note:{reset} {note}");
    }
    for help in &d.helps {
        let _ = writeln!(out, " {blue}help:{reset} {help}");
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic_codes::{DiagnosticCode, TypeDiagnosticCode};

    #[test]
    fn render_preserves_context_and_aligns_multibyte_source() {
        let mut map = SourceMap::new();
        let id = map.add("scope.nepl", "\t名前 abc値\nnext\n".into());
        let d = Diagnostic::error_with_code(
            DiagnosticCode::Type(TypeDiagnosticCode::AnnotationMismatch),
            "wrong type",
            Span::new(id, 11, 20),
        )
        .with_secondary_label(Span::new(id, 1, 7), Some("declared here".into()))
        .with_note("why")
        .with_help("how");
        for style in [DiagnosticStyle::Plain, DiagnosticStyle::Ansi] {
            let mut rendered = render_diagnostic(&d, &map, style);
            for code in ["0", "1", "31", "34"] {
                rendered = rendered.replace(&alloc::format!("\x1b[{code}m"), "");
            }
            assert!(rendered.contains("scope.nepl:1:8"), "{rendered}");
            assert!(
                rendered.contains(" |     名前 abc値\n       |             ^^\n"),
                "{rendered}"
            );
            assert!(rendered.contains("note: scope.nepl:1:2: declared here"));
            assert!(rendered.contains("note: why\n help: how\n"));
        }
    }

    #[test]
    fn multiline_markers_preserve_display_width_and_exclude_the_next_line() {
        for newline in ["\n", "\r\n"] {
            let mut map = SourceMap::new();
            let text = ["a🍎 値", "\t二行目 終", "次", ""].join(newline);
            let start = text.find('値').unwrap() as u32;
            let end = text.find(" 終").unwrap() as u32;
            let limit = text.find('次').unwrap() as u32;
            let id = map.add("multi.nepl", text);
            let d = Diagnostic::error_with_code(
                DiagnosticCode::Type(TypeDiagnosticCode::AnnotationMismatch),
                "wrong type",
                Span::new(id, start, end),
            )
            .with_secondary_label(Span::new(id, 0, limit), Some("expression".into()));
            let rendered = render_diagnostic(&d, &map, DiagnosticStyle::Plain);
            assert!(rendered.contains("multi.nepl:1:4\n"), "{rendered}");
            assert!(
                rendered.contains("1 | a🍎 値\n       |     ^^\n"),
                "{rendered}"
            );
            assert!(
                rendered.contains("2 |     二行目 終\n       | ^^^^^^^^^^\n"),
                "{rendered}"
            );
            assert!(
                rendered.contains("note: multi.nepl:1:1: expression\n"),
                "{rendered}"
            );
            assert_eq!(rendered.matches("二行目").count(), 2, "{rendered}");
            assert!(
                !rendered.contains('次') && !rendered.contains('\r'),
                "{rendered}"
            );
        }
    }

    #[test]
    fn long_ranges_keep_both_ends_and_empty_eof_has_a_caret() {
        let mut map = SourceMap::new();
        let text = "one\ntwo\nthree\nfour\nfive\nsix\n";
        let end = text.len() as u32;
        let id = map.add("long.nepl", text.into());
        let code = DiagnosticCode::Type(TypeDiagnosticCode::AnnotationMismatch);
        let d = Diagnostic::error_code(code, Span::new(id, 0, end));
        let rendered = render_diagnostic(&d, &map, DiagnosticStyle::Plain);
        assert!(
            rendered.contains("1 | one") && rendered.contains("6 | six"),
            "{rendered}"
        );
        assert_eq!(rendered.matches("... |").count(), 1, "{rendered}");
        assert!(
            !rendered.contains("three") && !rendered.contains("7 |"),
            "{rendered}"
        );
        let d = Diagnostic::error_code(code, Span::empty(id, end));
        let rendered = render_diagnostic(&d, &map, DiagnosticStyle::Plain);
        assert!(
            rendered.contains("long.nepl:7:1\n     7 | \n       | ^\n"),
            "{rendered}"
        );
    }
}

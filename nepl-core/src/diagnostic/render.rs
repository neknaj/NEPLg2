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
    let text = position.and_then(|_| map.line_str(span.file_id, line));
    let source = text.unwrap_or_default();
    let start = boundary(source, byte_column);
    let end = boundary(source, start.saturating_add(span.len() as usize));
    Location {
        path,
        line: line + 1,
        column: source[..start].chars().count() + 1,
        text,
        start,
        end,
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
    if let Some(line) = loc.text {
        let gutter = 4.max(loc.line.ilog10() as usize + 1);
        let source = line.replace('\t', "    ");
        let prefix = line[..loc.start].replace('\t', "    ");
        let selected = line[loc.start..loc.end].replace('\t', "    ");
        let _ = writeln!(out, "  {blue}{:>gutter$} |{reset} {source}", loc.line);
        let _ = write!(
            out,
            "  {:gutter$} {blue}|{reset} {}{color}{bold}{}{reset}",
            "",
            " ".repeat(prefix.width()),
            "^".repeat(selected.width().max(1)),
        );
        if let Some(label) = &d.primary.message {
            let _ = write!(out, " {label}");
        }
        out.push('\n');
    }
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
}

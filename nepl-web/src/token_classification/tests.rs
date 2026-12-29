use super::*;
use crate::{lex, parse_tokens, FileId};
use nepl_core::semantic_trace::build_token_semantics;

fn ident(span: Span) -> Token {
    Token { kind: TokenKind::Ident("name".into()), span }
}

fn definitions() -> (NameResolutionTrace, usize, usize) {
    let source = "#no_prelude\nfn identity %fn i32 i32 \\value: value\n";
    let file = FileId(1);
    let module = parse_tokens(file, lex(file, source)).module.unwrap();
    let mut trace = NameResolutionTrace::analyze(&module, None, true);
    let function = trace.defs.iter().position(|d| d.kind == "fn").unwrap();
    let parameter = trace.defs.iter().position(|d| d.kind == "param").unwrap();
    trace.refs.clear();
    trace.defs[function].span = Span::new(FileId(2), 10, 11);
    trace.defs[parameter].span = Span::new(FileId(1), 10, 11);
    (trace, function, parameter)
}

fn reference(span: Span, target: Option<usize>) -> NameRefTrace {
    NameRefTrace {
        name: "name".into(),
        span,
        scope_depth: 0,
        resolved_def_id: target,
        candidate_def_ids: target.into_iter().collect(),
    }
}

fn roles(rows: &[TokenClassificationTrace]) -> Vec<(usize, &'static str)> {
    rows.iter().map(|row| (row.token_index, row.role)).collect()
}

#[test]
fn references_keep_file_identity_duplicate_positions_and_first_equal_width() {
    let (mut trace, function, parameter) = definitions();
    let position = Span::new(FileId(0), 10, 11);
    let missing = Span::new(FileId(0), 18, 19);
    let end = Span::empty(FileId(0), 20);
    let tokens = [
        ident(position),
        ident(trace.defs[parameter].span),
        ident(position),
        ident(end),
        ident(missing),
    ];
    trace.refs = vec![
        reference(Span::new(FileId(0), 0, 20), Some(parameter)),
        reference(position, Some(function)),
        reference(position, Some(parameter)),
        reference(missing, None),
    ];
    let rows = build_token_classifications(&tokens, &[], &trace);
    assert_eq!(roles(&rows), [
        (0, "function_name"),
        (1, "parameter_name"),
        (2, "function_name"),
        (3, "parameter_name"),
    ]);
    assert_eq!(rows[0].enclosing_span, position);
    assert_eq!(rows[3].enclosing_span, trace.refs[0].span);
    // 表示用の空の字句は分類するが、意味検査では直前の参照に含めない。
    let semantics = build_token_semantics(&tokens, &[], &trace);
    assert!(semantics[3].reference(&trace).is_none());
    trace.refs.swap(1, 2);
    let reversed = build_token_classifications(&tokens, &[], &trace);
    assert_eq!(reversed[0].role, "parameter_name");
    assert_eq!(reversed[2].role, "parameter_name");
}

#[test]
fn percent_uses_outer_span_and_type_tokens_use_the_inner_span() {
    let file = FileId(0);
    let outer = Span::new(file, 2, 10);
    let name = Span::new(file, 5, 9);
    let tokens = [
        Token { kind: TokenKind::Percent, span: Span::new(file, 2, 3) },
        ident(name),
        ident(Span::new(file, 3, 4)),
        ident(Span::new(file, 8, 10)),
        ident(Span::new(FileId(1), 5, 9)),
    ];
    let range = SyntaxRangeTrace {
        kind: "type_annotation",
        role: "type_constructor",
        span: outer,
        inner_span: Some(name),
    };
    let tied = SyntaxRangeTrace { role: "function_signature", ..range.clone() };
    let positions = TokenIndex::matching(&tokens, |_| true);
    let mut best = vec![None; tokens.len()];
    classify_types(&tokens, &positions, &[range, tied], &mut best);
    let rows: Vec<_> = best.into_iter().flatten().map(|(_, item)| item).collect();
    assert_eq!(roles(&rows), [(0, "type_constructor"), (1, "type_constructor")]);
    assert_eq!(rows[0].enclosing_span, outer);
    assert_eq!(rows[1].enclosing_span, outer);
}

#[test]
fn typed_calls_replace_equal_priorities_and_append_absent_tokens_in_order() {
    let (trace, function, parameter) = definitions();
    let tokens = [
        ident(Span::new(FileId(0), 1, 2)),
        ident(trace.defs[parameter].span),
        ident(Span::new(FileId(0), 5, 6)),
        ident(trace.defs[function].span),
    ];
    let mut rows = build_token_classifications(&tokens, &[], &trace);
    assert_eq!(roles(&rows), [(1, "parameter_name"), (3, "function_name")]);
    let mut semantics = build_token_semantics(&tokens, &[], &trace);
    for item in &mut semantics {
        item.selected_resolved_def_id = Some(function);
    }
    add_typed_callee_token_classifications(&tokens, &semantics, &trace, &mut rows);
    assert_eq!(roles(&rows), [
        (1, "function_name"),
        (3, "function_name"),
        (0, "function_name"),
        (2, "function_name"),
    ]);
}

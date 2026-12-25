use nepl_core::ast::{Literal, PrefixItem, Stmt};
use nepl_core::diagnostic_codes::{DiagnosticCode, ParserDiagnosticCode};
use nepl_core::span::FileId;
use nepl_core::{lexer, parser};

#[test]
fn missing_intrinsic_arguments_point_to_the_delimiter() {
    for (args, location, token) in [
        ("(,1)", 1, ","),
        ("(,)", 1, ","),
        ("(1,,3)", 3, ","),
        ("(1, ,3)", 4, ","),
        ("(1,)", 3, ")"),
    ] {
        let head = "#intrinsic \"store\" <i32> ";
        let source = format!("{head}{args}\n");
        let file = FileId(7);
        let parsed = parser::parse_tokens(file, lexer::lex(file, &source));
        let [diag] = parsed.diagnostics.as_slice() else {
            panic!("{source}: {:?}", parsed.diagnostics);
        };
        assert_eq!(
            diag.code,
            DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected)
        );
        let span = diag.primary.span;
        assert_eq!(span.start as usize, head.len() + location, "{source}");
        assert_eq!(&source[span.start as usize..span.end as usize], token);
        assert!(!diag.helps.is_empty(), "{source}");
    }
}

#[test]
fn empty_intrinsic_list_and_grouped_arguments_have_distinct_arities() {
    for (syntax, count) in [
        ("\"unreachable\" <> ()", 0),
        ("\"unreachable\" ()", 0),
        ("\"example\" (())", 1),
        ("\"store\" <i32> (1, (add 2 3))", 2),
    ] {
        let source = format!("#intrinsic {syntax}\n");
        let file = FileId(7);
        let parsed = parser::parse_tokens(file, lexer::lex(file, &source));
        assert!(
            parsed.diagnostics.is_empty(),
            "{syntax}: {:?}",
            parsed.diagnostics
        );
        let module = parsed.module.unwrap();
        let [Stmt::Expr(expr)] = module.root.items.as_slice() else {
            panic!("{syntax}: {:?}", module.root);
        };
        let [PrefixItem::Intrinsic(intrinsic, _)] = expr.items.as_slice() else {
            panic!("{syntax}: {:?}", expr.items);
        };
        assert_eq!(intrinsic.args.len(), count, "{syntax}");
    }
}

fn check_literals(input: &str) {
    let file = FileId(7);
    let parsed = parser::parse_tokens(file, lexer::lex(file, input));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = parsed.module.expect("parsed module");
    let [Stmt::Expr(expr)] = module.root.items.as_slice() else {
        panic!("expected one expression: {:?}", module.root);
    };
    let items = match expr.items.as_slice() {
        [PrefixItem::Match(m, _)] => &m.scrutinee.items,
        [PrefixItem::Group(group, _)] => &group.items,
        items => items,
    };
    let [PrefixItem::Symbol(_), PrefixItem::Literal(Literal::Int(n), si), PrefixItem::Literal(Literal::Float(x), sf)] =
        items
    else {
        panic!("expected two signed arguments: {items:?}");
    };
    assert_eq!(n, "-2147483648");
    assert_eq!(x, "-1.5");
    assert_eq!(&input[si.start as usize..si.end as usize], n);
    assert_eq!(&input[sf.start as usize..sf.end as usize], x);
}

#[test]
fn closing_parenthesis_ends_the_group_before_the_next_argument() {
    let source = "f (-1) () 2\n";
    let file = FileId(7);
    let parsed = parser::parse_tokens(file, lexer::lex(file, source));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = parsed.module.unwrap();
    let [Stmt::Expr(expr)] = module.root.items.as_slice() else {
        panic!("expected expression");
    };
    let [_, PrefixItem::Group(_, group), PrefixItem::Literal(Literal::Unit, unit), _] =
        expr.items.as_slice()
    else {
        panic!("{:?}", expr.items);
    };
    assert_eq!(&source[group.start as usize..group.end as usize], "(-1)");
    assert_eq!(&source[unit.start as usize..unit.end as usize], "()");
}

#[test]
fn signed_arguments_in_line() {
    check_literals("f -2147483648 -1.5\n");
}

#[test]
fn signed_arguments_in_group() {
    check_literals("(f -2147483648 -1.5)\n");
}

#[test]
fn signed_arguments_in_match_scrutinee() {
    check_literals("match f -2147483648 -1.5:\n    _:\n        1\n");
}

use nepl_core::ast::{Literal, PrefixItem, Stmt};
use nepl_core::diagnostic_codes::{DiagnosticCode, ParserDiagnosticCode};
use nepl_core::span::FileId;
use nepl_core::{lexer, parser};

#[test]
fn parentheses_are_only_used_to_diagnose_the_first_forbidden_token() {
    for example in [
        "add (mul 2 3) 4",
        "f (-1) () 2",
        "match f (add 1 2):\n    _: 0",
        "let f %fn bool (fn i32 i32) pick",
        "let v %(Vec i32) new",
        "let unit_value ()",
        "let pair (1, 2)",
        "fn twice %fn i32 i32 (x): add x x",
        "fn f <(i32)->i32> (x): x",
        "#intrinsic \"unreachable\" <> ()",
        "#intrinsic \"store\" <i32> (1, (add 2 3))",
        "#intrinsic \"store\" <i32> (1,,3)",
        "#extern \"env\" \"test\" fn emit <(i32)->i32>",
        "#extern \"env\" \"test\" fn emit %fn (i32) i32",
        "#entry start()",
        "#if[target=core&(wasm|llvm)]",
        "f )",
        "(f -2147483648 -1.5",
        "let label \"あ\" (1)",
    ] {
        let source = format!("// 診断の列は UTF-8 で数える\n{example}\n");
        let file = FileId(7);
        let parsed = parser::parse_tokens(file, lexer::lex(file, &source));
        assert!(parsed.module.is_none(), "{example}");
        let [diag] = parsed.diagnostics.as_slice() else {
            panic!("{example}: {:?}", parsed.diagnostics);
        };
        assert_eq!(
            diag.code,
            DiagnosticCode::Parser(ParserDiagnosticCode::ParenthesesNotAllowed)
        );
        let span = diag.primary.span;
        let start = source.find(['(', ')']).unwrap();
        assert_eq!(span.start as usize, start, "{example}");
        assert_eq!(span.end as usize, start + 1, "{example}");
        assert!(!diag.helps.is_empty());
    }
}

#[test]
fn parentheses_in_literals_and_comments_are_data() {
    let file = FileId(7);
    for input in [
        "\"(x)\"\n",
        "'('\n",
        "')'\n",
        "// ()\nunit\n",
        "#extern \"a(b)\" \"(test)\" fn emit %fn i32 i32\n",
        "#entry start // ()\n",
        "#intrinsic \"example\" '('\n",
        "mlstr:\n    ##: ()\n",
    ] {
        let parsed = parser::parse_tokens(file, lexer::lex(file, input));
        assert!(parsed.diagnostics.is_empty(), "{input}: {:?}", parsed.diagnostics);
        assert!(parsed.module.is_some());
    }
}

#[test]
fn intrinsic_operands_use_prefix_values_or_one_expression_per_line() {
    for (syntax, sizes) in [
        ("\"unreachable\"", vec![]),
        ("\"unreachable\" <>", vec![]),
        ("\"example\" unit", vec![1]),
        ("\"store\" <i32> ptr 42", vec![1, 1]),
        ("\"store\" <i32> &ptr -2", vec![2, 1]),
        ("\"get_field\" obj \"name\"", vec![1, 1]),
        ("\"store\" <i32>:\n    ptr\n    add 2 3", vec![1, 3]),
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
        let actual: Vec<_> = intrinsic.args.iter().map(|arg| arg.items.len()).collect();
        assert_eq!(actual, sizes, "{syntax}");
    }
}

#[test]
fn intrinsic_layout_ends_before_the_next_statement_but_allows_a_pipe() {
    for (tail, len) in [("", 1), ("|> inspect\n", 3)] {
        let input = format!("#intrinsic \"load\" <i32>:\n    add ptr 4\n{tail}consume 42\n");
        let file = FileId(0);
        let parsed = parser::parse_tokens(file, lexer::lex(file, &input));
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = parsed.module.unwrap();
        let [Stmt::Expr(first), Stmt::Expr(next)] = module.root.items.as_slice() else {
            panic!("{:?}", module.root);
        };
        let PrefixItem::Intrinsic(item, _) = &first.items[0] else {
            panic!("{first:?}");
        };
        assert_eq!(item.args.len(), 1);
        assert_eq!(item.args[0].items.len(), 3);
        assert_eq!(first.items.len(), len);
        assert_eq!(next.items.len(), 2);
        assert_eq!(next.span.start as usize, input.find("consume").unwrap());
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
fn signed_arguments_in_line() {
    check_literals("f -2147483648 -1.5\n");
}

#[test]
fn signed_arguments_in_match_scrutinee() {
    check_literals("match f -2147483648 -1.5:\n    _:\n        1\n");
}

#[test]
fn isolated_angles_cannot_become_a_second_form_of_expression_ascription() {
    for expr in [
        "let n <i32> 1",
        "keep <i32> 1",
        "1 |> keep <i32>",
        "match keep <i32> 1:\n        _: 0",
        "keep<> 1",
        "keep<i32,> 1",
    ] {
        let source = format!("// 型引数と注釈の境界\nfn f %fn void i32 \\void:\n    {expr}\n");
        let file = FileId(3);
        let parsed = parser::parse_tokens(file, lexer::lex(file, &source));
        let diag = parsed.diagnostics.first().expect("expected a diagnostic");
        assert_eq!(diag.code, DiagnosticCode::Parser(ParserDiagnosticCode::LegacySyntaxToken), "{expr}");
        let start = source.find('<').unwrap();
        assert_eq!(diag.primary.span.start as usize, start, "{expr}");
        assert_eq!(diag.primary.span.end as usize, start + 1, "{expr}");
    }
}

#[test]
fn type_ascription_and_explicit_arguments_have_distinct_positions() {
    for expr in ["let n %i32 1", "keep<i32> 1", "keep %i32 1", "1 |> %i32 keep<i32>",
                 "#intrinsic \"store\" <i32> 16 7"] {
        let source = format!("fn f %fn void i32 \\void:\n    {expr}\n");
        let file = FileId(3);
        let parsed = parser::parse_tokens(file, lexer::lex(file, &source));
        assert!(parsed.diagnostics.is_empty(), "{expr}: {:?}", parsed.diagnostics);
    }
}

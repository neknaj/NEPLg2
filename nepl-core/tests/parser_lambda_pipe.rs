use nepl_core::ast::{FnBody, PrefixExpr, PrefixItem, Stmt};
use nepl_core::diagnostic_codes::{DiagnosticCode, ParserDiagnosticCode};
use nepl_core::span::FileId;
use nepl_core::{lexer, parser};

fn parse(source: &str) -> parser::ParseResult {
    let file = FileId(0);
    parser::parse_tokens(file, lexer::lex(file, source))
}

fn lambda_body(item: &PrefixItem) -> &PrefixExpr {
    let PrefixItem::Block(block, _) = item else {
        panic!("{item:?}");
    };
    let [Stmt::FnDef(def), Stmt::Expr(_)] = block.items.as_slice() else {
        panic!("{block:?}");
    };
    assert!(def.is_lambda);
    let FnBody::Parsed(body) = &def.body else {
        panic!("{def:?}");
    };
    let [Stmt::Expr(expr)] = body.items.as_slice() else {
        panic!("{body:?}");
    };
    expr
}

#[test]
fn inline_and_indented_lambdas_keep_inner_and_outer_pipes_separate() {
    for lambda in [
        "\\x x |> inner",
        "\\x: x |> inner",
        "\\x:\n    x |> inner",
        "\\x:\n    x\n    |> inner",
    ] {
        for tail in ["", "|> finish\n"] {
            let source = format!("42\n|> apply {lambda}\n{tail}consume 7\n");
            let parsed = parse(&source);
            assert!(
                parsed.diagnostics.is_empty(),
                "{source}\n{:?}",
                parsed.diagnostics
            );
            let root = parsed.module.unwrap().root;
            let [Stmt::Expr(chain), Stmt::Expr(next)] = root.items.as_slice() else {
                panic!("{source}\n{root:?}");
            };
            assert_eq!(next.span.start as usize, source.find("consume").unwrap());
            assert_eq!(next.items.len(), 2);
            let body = lambda_body(&chain.items[3]);
            let [_, PrefixItem::Pipe(pipe), _] = body.items.as_slice() else {
                panic!("{source}\n{body:?}");
            };
            assert_eq!(pipe.start as usize, source.find("|> inner").unwrap());
            if tail.is_empty() {
                assert_eq!(chain.items.len(), 4);
            } else {
                let [_, _, _, _, PrefixItem::Pipe(outer), _] = chain.items.as_slice() else {
                    panic!("{source}\n{chain:?}");
                };
                assert_eq!(outer.start as usize, source.find("|> finish").unwrap());
            }
        }
    }
}

#[test]
fn nested_lambdas_resume_the_chain_at_each_indentation_level() {
    let source = r"42
|> apply \x: x
|> apply \y:
    y
    |> apply \z:
        z
        |> first
    |> second
|> third
";
    let parsed = parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let root = parsed.module.unwrap().root;
    let [Stmt::Expr(outer)] = root.items.as_slice() else {
        panic!("{root:?}");
    };
    assert_eq!(lambda_body(&outer.items[3]).items.len(), 1);
    let middle = lambda_body(&outer.items[6]);
    let inner = lambda_body(&middle.items[3]);
    for (expr, length, tail) in [
        (inner, 3, "first"),
        (middle, 6, "second"),
        (outer, 9, "third"),
    ] {
        assert_eq!(expr.items.len(), length, "{expr:?}");
        let PrefixItem::Pipe(pipe) = &expr.items[length - 2] else {
            panic!("{expr:?}");
        };
        assert_eq!(
            pipe.start as usize,
            source.find(&format!("|> {tail}")).unwrap()
        );
    }
}

#[test]
fn block_expressions_accept_a_pipe_and_stop_before_another_statement() {
    for input in [
        "block 42",
        "block:\n    42",
        "transform block 42",
        "transform: 42",
        "transform:\n    42",
        "match 42:\n    _: 42",
        "if true:\n    then: 42\n    else: 7",
        "mlstr:\n    ##: text",
    ] {
        let source = format!("{input}\n|> finish\nconsume 7\n");
        let parsed = parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}\n{:?}",
            parsed.diagnostics
        );
        let root = parsed.module.unwrap().root;
        let [Stmt::Expr(chain), Stmt::Expr(next)] = root.items.as_slice() else {
            panic!("{source}\n{root:?}");
        };
        let [.., PrefixItem::Pipe(pipe), _] = chain.items.as_slice() else {
            panic!("{source}\n{chain:?}");
        };
        assert_eq!(pipe.start as usize, source.find("|> finish").unwrap());
        assert_eq!(next.span.start as usize, source.find("consume").unwrap());
        if let PrefixItem::Literal(_, span) = &chain.items[0] {
            assert!(span.end <= pipe.start, "{source}\n{chain:?}");
        }
    }
}

#[test]
fn a_later_pipe_cannot_supply_an_empty_lambda_body() {
    for lambda in ["\\x", "\\x:", "\\x: ;"] {
        let input = format!("42 |> apply {lambda}\n|> finish\n");
        let parsed = parse(&input);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|d| { d.code == DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected) }),
            "{input}\n{:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn parentheses_remain_forbidden_on_both_sides_of_the_boundary() {
    for source in [
        "42 |> apply \\x: (x)\n|> finish\n",
        "42 |> apply \\x:\n    x\n|> (finish)\n",
    ] {
        let parsed = parse(source);
        assert!(parsed.module.is_none());
        let [error] = parsed.diagnostics.as_slice() else {
            panic!("{:?}", parsed.diagnostics);
        };
        assert_eq!(
            error.code,
            DiagnosticCode::Parser(ParserDiagnosticCode::ParenthesesNotAllowed)
        );
        assert_eq!(error.primary.span.start as usize, source.find('(').unwrap());
    }
}

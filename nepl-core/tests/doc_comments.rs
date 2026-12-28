use std::path::PathBuf;

use nepl_core::ast::{Directive, FnBody, Stmt, TraitCapability, Visibility};
use nepl_core::diagnostic_codes::{DiagnosticCode, ParserDiagnosticCode};
use nepl_core::loader::Loader;
use nepl_core::span::FileId;
use nepl_core::{lexer, parser};

fn stdlib_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../stdlib")
}

#[test]
fn slash_colon_doc_comment_attaches_to_defs() {
    let src = r#"#no_prelude
//: # VecLike
struct VecLike:
    len <i32>

//: value を返す
fn answer %fn void i32 \void:
    42
"#;
    let mut loader = Loader::new(stdlib_root());
    let loaded = loader
        .load_inline(PathBuf::from("doc_test.nepl"), src.to_string())
        .expect("load");

    let mut found_struct = false;
    let mut found_fn = false;
    for item in &loaded.module.root.items {
        match item {
            Stmt::StructDef(def) if def.name.name == "VecLike" => {
                found_struct = true;
                assert_eq!(def.doc.as_deref(), Some("# VecLike"));
            }
            Stmt::FnDef(def) if def.name.name == "answer" => {
                found_fn = true;
                assert_eq!(def.doc.as_deref(), Some("value を返す"));
            }
            _ => {}
        }
    }

    assert!(found_struct);
    assert!(found_fn);
}

#[test]
fn stdlib_hashmap_struct_doc_is_attached_to_hashmap_struct() {
    let mut loader = Loader::new(stdlib_root());
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../stdlib/alloc/collections/hashmap.nepl");
    let loaded = loader.load(&path).expect("load stdlib hashmap");

    let hashmap = loaded
        .module
        .root
        .items
        .iter()
        .find_map(|item| match item {
            Stmt::StructDef(def) if def.name.name == "HashMap" => Some(def),
            _ => None,
        })
        .expect("HashMap struct");

    let doc = hashmap.doc.as_deref().expect("HashMap doc");
    assert!(doc.lines().any(|line| line == "## HashMap"));
    assert!(doc.contains("[要素数/ようそすう]"));
    assert!(doc.contains("tombstone 数"));
    assert!(doc.contains("storage"));
    assert!(doc.contains("hasher"));
    assert!(!doc.contains("# hashmap"));
}

#[test]
fn stdlib_fenwick_module_doc_is_separate_from_struct_doc() {
    let mut loader = Loader::new(stdlib_root());
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../stdlib/alloc/collections/fenwick.nepl");
    let loaded = loader.load(&path).expect("load stdlib fenwick");

    let module_doc = loaded.module.doc.as_deref().expect("module doc");
    assert!(module_doc.contains("# fenwick"));
    assert!(module_doc.contains("Fenwick Tree"));

    let fenwick = loaded
        .module
        .root
        .items
        .iter()
        .find_map(|item| match item {
            Stmt::StructDef(def) if def.name.name == "Fenwick" => Some(def),
            _ => None,
        })
        .expect("Fenwick struct");

    let struct_doc = fenwick.doc.as_deref().expect("Fenwick doc");
    assert!(struct_doc.contains("## Fenwick"));
    assert!(struct_doc.contains("所有者"));
}

#[test]
fn trait_and_impl_methods_preserve_their_own_documentation() {
    let source = r#"//: 順序
pub trait Order:
    #capability copy
    //: [比較/ひかく]
    //:
    //: 同順位を除く。
    pub fn lt %fn Self fn Self bool \a\b:
        false
    //: 同順位を含む。
    fn le %fn Self fn Self bool \a\b:
        true

//: 整数
impl Order for i32:
    //: 先頭
    pub fn lt %fn i32 fn i32 bool \a\b:
        false
    fn le %fn i32 fn i32 bool \a\b:
        true

impl i32:
    //: 公開
    pub fn value %fn i32 i32 \x:
        x
"#;
    let file = FileId(7);
    let parsed = parser::parse_tokens(file, lexer::lex(file, source));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = parsed.module.unwrap();
    let [Stmt::Trait(decl), Stmt::Impl(implementation), Stmt::Impl(inherent)] =
        module.root.items.as_slice()
    else {
        panic!("unexpected items: {:?}", module.root);
    };
    assert_eq!(decl.doc.as_deref(), Some("順序"));
    assert_eq!(decl.capabilities, [TraitCapability::Copy]);
    assert_eq!(decl.methods.len(), 2);
    assert_eq!(decl.methods[0].name.name, "lt");
    assert_eq!(decl.methods[0].vis, Visibility::Pub);
    assert_eq!(decl.methods[1].vis, Visibility::Private);
    assert_eq!(
        decl.methods[0].doc.as_deref(),
        Some("[比較/ひかく]\n\n同順位を除く。")
    );
    assert_eq!(decl.methods[1].name.name, "le");
    assert_eq!(decl.methods[1].doc.as_deref(), Some("同順位を含む。"));
    assert_eq!(implementation.doc.as_deref(), Some("整数"));
    assert_eq!(implementation.methods.len(), 2);
    assert_eq!(implementation.methods[0].vis, Visibility::Pub);
    assert_eq!(implementation.methods[1].vis, Visibility::Private);
    assert_eq!(implementation.methods[0].doc.as_deref(), Some("先頭"));
    assert_eq!(implementation.methods[1].doc, None);
    assert_eq!(inherent.doc, None);
    assert_eq!(inherent.methods[0].doc.as_deref(), Some("公開"));
    assert_eq!(inherent.methods[0].vis, Visibility::Pub);
}

#[test]
fn dangling_method_docs_do_not_consume_the_next_declaration() {
    for head in ["trait Show:", "impl Show for i32:", "impl i32:"] {
        let source = format!("{head}\n    //: 説明\nfn next %fn void i32 \\void:\n    0\n");
        let file = FileId(7);
        let parsed = parser::parse_tokens(file, lexer::lex(file, &source));
        let [diag] = parsed.diagnostics.as_slice() else {
            panic!("{source}: {:?}", parsed.diagnostics);
        };
        assert_eq!(
            diag.code,
            DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected)
        );
        let span = diag.primary.span;
        assert_eq!(&source[span.start as usize..span.end as usize], "//: 説明");
        assert!(diag.helps.iter().any(|help| help.contains("`fn`")));
        let module = parsed.module.unwrap();
        let [_, Stmt::FnDef(next)] = module.root.items.as_slice() else {
            panic!("{source}: {:?}", module.root);
        };
        assert_eq!(next.name.name, "next");
        assert_eq!(next.doc, None);
    }
}

#[test]
fn invalid_member_reports_one_error_and_recovers_at_the_next_method() {
    for (head, invalid, token) in [
        ("trait Show:", "let value 0", "let"),
        (
            "impl Show for i32:",
            "struct Invalid:\n        field %i32",
            "struct",
        ),
        ("impl i32:", "fn alias @target;", "alias"),
    ] {
        let source = format!(
            "{head}\n    //: 不正\n    {invalid}\n    //: 正常\n    fn show %fn i32 i32 \\x:\n        x\n"
        );
        let file = FileId(7);
        let parsed = parser::parse_tokens(file, lexer::lex(file, &source));
        let [diag] = parsed.diagnostics.as_slice() else {
            panic!("{source}: {:?}", parsed.diagnostics);
        };
        assert_eq!(
            diag.code,
            DiagnosticCode::Parser(ParserDiagnosticCode::TokenExpected)
        );
        let span = diag.primary.span;
        assert_eq!(&source[span.start as usize..span.end as usize], token);
        assert!(diag.helps.iter().any(|help| help.contains("`fn`")));
        let module = parsed.module.unwrap();
        let methods = match module.root.items.as_slice() {
            [Stmt::Trait(decl)] => &decl.methods,
            [Stmt::Impl(implementation)] => &implementation.methods,
            _ => panic!("{source}: {:?}", module.root),
        };
        assert_eq!(methods.len(), 1);
        assert_eq!(methods[0].doc.as_deref(), Some("正常"));
    }
}

#[test]
fn initial_indentation_preserves_module_docs_and_declaration_docs() {
    for tail in [
        "",
        "#no_prelude\n",
        "#no_prelude\n//: 答え\nfn answer %fn void i32 \\void: 42\n",
    ] {
        let source = format!("#indent 4\n//: # 数値\n//: 説明\n{tail}");
        let parsed = parser::parse_tokens(FileId(0), lexer::lex(FileId(0), &source));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let module = parsed.module.unwrap();
        assert_eq!(module.doc.as_deref(), Some("# 数値\n説明"));
        assert!(matches!(
            module.directives.first(),
            Some(Directive::IndentWidth { width: 4, .. })
        ));
        assert!(matches!(
            module.root.items.first(),
            Some(Stmt::Directive(Directive::IndentWidth { width: 4, .. }))
        ));
        if tail.contains("fn answer") {
            let Some(Stmt::FnDef(f)) = module.root.items.last() else {
                panic!("missing function")
            };
            assert_eq!(f.doc.as_deref(), Some("答え"));
        }
    }
    let source = "#indent 4\n//: # 関数\nfn answer %fn void i32 \\void: 42\n";
    let parsed = parser::parse_tokens(FileId(0), lexer::lex(FileId(0), source));
    let module = parsed.module.unwrap();
    assert_eq!(module.doc, None);
    let Some(Stmt::FnDef(f)) = module.root.items.last() else {
        panic!("missing function")
    };
    assert_eq!(f.doc.as_deref(), Some("# 関数"));
}

#[test]
fn documentation_on_either_side_of_a_profile_gate_belongs_to_one_function() {
    for prefix in [
        "//: 先頭\n#if[profile=debug]",
        "#if[profile=debug]\n//: 先頭",
        "#indent 4\n//: 先頭\n\n// 通常のコメント\n#if[profile=debug]\n",
        "#no_prelude\n//: 先頭\n#if[profile=debug]",
    ] {
        let source = format!(
            "{prefix}\npub fn answer %fn void i32 \\void: 42\nfn next %fn void i32 \\void: 0\n"
        );
        let file = FileId(3);
        let parsed = parser::parse_tokens(file, lexer::lex(file, &source));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let module = parsed.module.unwrap();
        assert_eq!(module.doc, None);
        let [
            ..,
            Stmt::Directive(Directive::IfProfile { profile, span }),
            Stmt::FnDef(answer),
            Stmt::FnDef(next),
        ] = module.root.items.as_slice()
        else {
            panic!("{source}: {:?}", module.root);
        };
        assert_eq!(profile, "debug");
        assert_eq!(
            &source[span.start as usize..span.end as usize],
            "#if[profile=debug]"
        );
        assert_eq!(answer.doc.as_deref(), Some("先頭"));
        assert_eq!(answer.vis, Visibility::Pub);
        assert_eq!(next.doc, None);
    }
}

#[test]
fn interleaved_docs_preserve_text_and_gate_order() {
    let source = r#"//: 対象を限定する。
#if[target=core & wasm | llvm]

//:
#test
// 説明には含めない。
//: #if[profile=release] は本文である。
#if[profile=debug]
/// 最後の行。
pub struct Point:
    x %i32
"#;
    let file = FileId(4);
    let parsed = parser::parse_tokens(file, lexer::lex(file, source));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = parsed.module.unwrap();
    assert_eq!(module.doc, None);
    let [
        Stmt::Directive(target),
        Stmt::Directive(test),
        Stmt::Directive(profile),
        Stmt::StructDef(point),
    ] = module.root.items.as_slice()
    else {
        panic!("{:?}", module.root);
    };
    assert!(matches!(target, Directive::IfTarget { target, .. } if target == "core & wasm | llvm"));
    assert!(matches!(test, Directive::Test { .. }));
    assert!(matches!(profile, Directive::IfProfile { profile, .. } if profile == "debug"));
    assert_eq!(
        module.directives,
        [target.clone(), test.clone(), profile.clone()]
    );
    assert_eq!(
        point.doc.as_deref(),
        Some("対象を限定する。\n\n#if[profile=release] は本文である。\n最後の行。")
    );
}

#[test]
fn pending_docs_stop_at_directives_expressions_and_block_boundaries() {
    let source = r#"#indent 4
//: モジュール
#if[target=core]
#import "core/math" as math
//: 取り込み
#test
#import "core/option" as opt
fn outer %fn void i32 \void:
    //: 局所関数
    #if[profile=release]
    fn local %fn void i32 \void: 7
    //: 式
    #test
    unit
    fn later %fn void i32 \void: 9
    0
    //: 内側
    #if[target=wasm]
fn next %fn void i32 \void: 1
"#;
    let file = FileId(5);
    let parsed = parser::parse_tokens(file, lexer::lex(file, source));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = parsed.module.unwrap();
    assert_eq!(module.doc.as_deref(), Some("モジュール"));
    let [.., Stmt::FnDef(outer), Stmt::FnDef(next)] = module.root.items.as_slice() else {
        panic!("{:?}", module.root);
    };
    assert_eq!(outer.doc, None);
    assert_eq!(next.doc, None);
    let FnBody::Parsed(block) = &outer.body else {
        panic!("expected a parsed function body");
    };
    let [_, Stmt::FnDef(local), _, Stmt::Expr(_), Stmt::FnDef(later), ..] =
        block.items.as_slice()
    else {
        panic!("{block:?}");
    };
    assert_eq!(local.doc.as_deref(), Some("局所関数"));
    assert_eq!(later.doc, None);
}

#[test]
fn invalid_gated_statement_does_not_describe_the_next_declaration() {
    let source = r#"#no_prelude
//: 無効な指令
#if[target=core]
#capability copy
fn next %fn void i32 \void: 1
"#;
    let file = FileId(6);
    let parsed = parser::parse_tokens(file, lexer::lex(file, source));
    let [diagnostic] = parsed.diagnostics.as_slice() else {
        panic!("{:#?}", parsed.diagnostics);
    };
    assert_eq!(
        diagnostic.code,
        DiagnosticCode::Parser(ParserDiagnosticCode::TokenUnexpected)
    );
    let span = diagnostic.primary.span;
    assert_eq!(&source[span.start as usize..span.end as usize], "#capability copy");
    let module = parsed.module.unwrap();
    let Some(Stmt::FnDef(next)) = module.root.items.last() else {
        panic!("{:?}", module.root);
    };
    assert_eq!(next.doc, None);
}

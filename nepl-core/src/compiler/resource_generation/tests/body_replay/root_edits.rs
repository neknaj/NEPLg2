use super::*;

#[test]
fn a_later_body_reuses_only_the_dependencies_and_keeps_current_positions() {
    let source = MAIN.replace("fn main", concat!(
        "fn earlier %fn i32 i32 \\x: x\n",
        "fn unused %fn void i32 \\void: 11111\n",
        "fn main",
    ));
    let last = source.replace(": 7", ": earlier 42");
    let both = last.replace(": 11111", ": 22222").replace("earlier 42", "earlier 53");
    let mut cache = session();
    for (step, input) in [&source, &last, &both, &source].into_iter().enumerate() {
        let actual = check(&mut cache, input, LIB).unwrap();
        let expected = check(&mut session(), input, LIB).unwrap();
        assert_eq!(actual.wasm, expected.wasm);
        assert_eq!(actual.wat_comments, expected.wat_comments);
        let stats = cache.body_prefix_stats();
        assert_eq!((stats.stores, stats.hits, stats.reused_functions), (1, step, step));
        assert_eq!(stats.checked_functions, 1 + (step + 1) * 3);
    }
    let invalid = source.replace(": 11111", ": false");
    let error = |cache: &mut ResourceSummaryValueCache| {
        let CoreError::Diagnostics(errors) = check(cache, &invalid, LIB).unwrap_err() else {
            panic!("expected a type mismatch")
        };
        errors
    };
    assert_eq!(error(&mut cache), error(&mut session()));
    assert_eq!(cache.body_prefix_stats().retained_functions, 0);
}

#[test]
fn intermediate_comments_and_later_signatures_remain_part_of_the_key() {
    let source = MAIN.replace("fn main", concat!(
        "fn earlier %fn void i32 \\void: 1\n",
        "// marker A\n",
        "fn another %fn i32 i32 \\x: x\n",
        "fn main",
    ));
    let comment = source.replace("// marker A", "// marker B");
    let declaration = comment.replace("another", "renamed");
    let mut cache = session();
    for (step, input) in [&source, &comment, &declaration].into_iter().enumerate() {
        let actual = check(&mut cache, input, LIB).unwrap();
        assert_eq!(actual.wasm, check(&mut session(), input, LIB).unwrap().wasm);
        let stats = cache.body_prefix_stats();
        assert_eq!((stats.stores, stats.reused_functions), (step + 1, 0));
    }
}

#[test]
fn a_later_body_cannot_cover_its_declaration_in_a_separately_supplied_ast() {
    let source = MAIN.replace("fn main", "fn first %fn void i32 \\void: 1\nfn main");
    let mut ast = with_dependency(&source, LIB);
    let Some(Stmt::FnDef(f)) = ast.root.items.last_mut() else { unreachable!() };
    let FnBody::Parsed(body) = &mut f.body else { unreachable!() };
    body.span.start = f.name.span.start;
    let compile = |cache: &mut ResourceSummaryValueCache, text: &str| {
        compile_ast(cache, &sources(text, LIB), ast.clone(), CompileOptions::default(), Some(5), None)
            .unwrap()
    };
    let mut cache = session();
    compile(&mut cache, &source);
    let edit = source.replace("fn main", "fn next");
    assert_eq!(compile(&mut cache, &edit).wasm, compile(&mut session(), &edit).wasm);
    assert_eq!(cache.body_prefix_stats().reused_functions, 0);
}

#[test]
fn a_later_body_recomputes_constraints_on_an_imported_callback() {
    let source = r#"#entry main
#target core
#no_prelude
#import "./lib" as { invoke, choose as select, binary }
fn previous %fn void i32 \void: 1
fn main %fn void i32 \void: invoke @select 42
"#;
    check_callback_edits(source, "@select", "@binary");
}

#[test]
fn a_field_accessor_in_a_later_body_cannot_reuse_the_old_declaration() {
    let source = MAIN.replace("fn main", concat!(
        "fn previous %fn void i32 \\void: 1\n",
        "fn project <.T,.I,.R> %fn .T fn .I .R \\obj\\idx:\n",
        "    #intrinsic \"get_field\" obj idx\n",
        "fn main",
    ));
    let mut cache = session();
    check(&mut cache, &source, LIB).unwrap();
    let edit = source.replace("obj idx", "idx obj");
    let second = check(&mut cache, &edit, LIB).unwrap();
    assert_eq!(second.wasm, check(&mut session(), &edit, LIB).unwrap().wasm);
    assert_eq!(cache.body_prefix_stats().stores, 2);
    assert_eq!(cache.body_prefix_stats().reused_functions, 0);
}

#[test]
fn a_cold_compile_records_capture_without_a_fictitious_lookup() {
    use crate::compiler::CompileStageTimings;
    let mut cache = session();
    for (step, input) in [MAIN, &MAIN.replace(": 7", ": 8")].into_iter().enumerate() {
        let mut times = CompileStageTimings::new();
        compile_module_in_session(
            with_dependency(input, LIB), Some(&sources(input, LIB)),
            CompileOptions::default(), CompilationArtifactOptions::default(),
            PublicInterfaceArtifactInputs::new(Some(5), None, &[]),
            ResourceSummaryProofArtifactCacheOptions {
                stdlib_content_hash: Some(17),
                ..ResourceSummaryProofArtifactCacheOptions::none()
            },
            SessionCaches { resources: Some(&mut cache), timings: Some((&mut times, || 0.0)), ..Default::default() },
        ).unwrap();
        let count = |label: &str| times.iter().filter(|entry| entry.stage == label).count();
        assert_eq!(count("typecheck_body_capture"), 1 - step);
        assert_eq!(count("typecheck_body_lookup"), step);
        assert_eq!(count("typecheck_body_restore"), step);
    }
}

#[test]
fn many_files_require_identical_dependencies_and_overload_order() {
    const COUNT: usize = 32;
    const LIBRARY: &str = r"pub fn pick %fn i32 i32 \x: x
pub fn pick %fn bool bool \x: x
";
    let compile = |cache: &mut ResourceSummaryValueCache, n: i32, reverse: bool, change: bool| {
        let source = alloc::format!(
            "#entry main\n#target core\n#no_prelude\n#import \"./lib\" as *\n\
             fn unused %fn void i32 \\void: 7\nfn main %fn void i32 \\void: pick {n}\n"
        );
        let mut map = sources(&source, LIBRARY);
        let mut module = with_dependency(&source, LIBRARY);
        if reverse {
            module.root.items.swap(0, 1);
        }
        let mut prefix = Vec::new();
        for i in 0..COUNT {
            let value = if change && i + 1 == COUNT { 42 } else { 17 };
            let text = alloc::format!("fn hidden_{i} %fn void i32 \\void: {value}\n");
            let path = alloc::format!("/item_{i}.nepl");
            let file = map.add(path.clone(), text.clone());
            map.record_import(FileId(1), &alloc::format!("./item_{i}"), path);
            let parsed = crate::parser::parse_tokens(file, crate::lexer::lex(file, &text));
            prefix.extend(parsed.module.unwrap().root.items);
        }
        prefix.append(&mut module.root.items);
        module.root.items = prefix;
        compile_ast(cache, &map, module, CompileOptions::default(), Some(5), None).unwrap()
    };
    let mut cache = session();
    for (n, reverse, change, stores, hits) in [
        (42, false, false, 1, 0),
        (43, false, false, 1, 1),
        (44, true, false, 2, 1),
        (45, true, false, 2, 2),
        (46, true, true, 3, 2),
        (47, false, true, 4, 2),
    ] {
        let actual = compile(&mut cache, n, reverse, change);
        let expected = compile(&mut session(), n, reverse, change);
        assert_eq!(actual.wasm, expected.wasm);
        assert_eq!(actual.wat_comments, expected.wat_comments);
        let stats = cache.body_prefix_stats();
        assert_eq!((stats.stores, stats.hits), (stores, hits));
        assert_eq!(stats.reused_functions, hits * (COUNT + 2));
    }
}

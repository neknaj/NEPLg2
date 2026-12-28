use super::*;

fn program(reverse: bool, body: &str) -> String {
    let mut defs = [
        r"fn read %fn i32 bool \_: true",
        r"fn read %fn i32 i32 \x: x",
        r"fn pair %fn bool fn bool i32 \x\_: if x 23 17",
        r"fn pair %fn i32 fn i32 i32 \x\_: x",
    ];
    if reverse {
        defs.reverse();
    }
    format!(
        r"#entry main
#target core
#no_prelude
{}
fn identity <.T> %fn .T .T \x: x
fn given %fn i32 i32 \x: x
fn number %fn void i32 \void: 11
fn main %fn void i32 \void:
    {body}
",
        defs.join("\n")
    )
}

fn conditional_program(reverse: bool, alternative: &str, body: &str) -> String {
    let integer = r"fn source %fn void i32 \void: 17";
    let mut defs = [integer, alternative];
    if reverse {
        defs.reverse();
    }
    program(reverse, body).replace("fn main", &format!("{}\nfn main", defs.join("\n")))
}

#[test]
fn later_branch_result_selects_the_same_overload_inline_and_in_a_block() {
    for reverse in [false, true] {
        for (body, expected) in [
            ("let x if true source 1\n    x", 17),
            ("let x given if true source source\n    x", 17),
            ("let x given if true:\n        then: source\n        else: source\n    x", 17),
            ("let x if true:\n        then: source\n        else: 1\n    x", 17),
            ("let x if true source true\n    if x 71 23", 23),
            ("let x if true:\n        then: source\n        else: true\n    if x 71 23", 23),
            ("let x if:\n        true\n        then: source\n        else: identity 1\n    x", 17),
            ("let x if true:\n        then: read 7\n        else: identity true\n    if x 23 17", 23),
        ] {
            let src = conditional_program(reverse, r"fn source %fn void bool \void: false", body);
            typecheck_src_with_target(&src, CompileTarget::Llvm);
            assert_eq!(run_main_i32(&src), expected, "{src}");
        }
    }
}

#[test]
fn a_value_and_an_overloaded_function_use_the_same_name_inside_an_argument() {
    for reverse in [false, true] {
        let mut definitions = [
            r"fn key %fn &i32 i32 \p: *p",
            r"fn key %fn &bool i32 \p: if *p 17 19",
        ];
        if reverse {
            definitions.reverse();
        }
        for (body, expected) in [
            ("right key key &item", 23),
            ("left key &item key", 23),
            ("right key wrap key &item", 23),
            ("right key key &flag", 17),
            ("left key key", 7),
            ("let get %fn &i32 i32 key\n    get &item", 23),
            ("let get %fn &bool i32 key\n    get &flag", 17),
            ("apply key &item", 23),
        ] {
            let src = format!(
                r##"#entry main
#target core
#no_prelude
#import "core/traits/copy/primitive" as *
{}
fn left %fn i32 fn i32 i32 \a\_: a
fn right %fn i32 fn i32 i32 \_\b: b
fn wrap %fn i32 i32 \a: a
fn apply %fn fn &i32 i32 fn &i32 i32 \f\p: f p
fn main %fn void i32 \void:
    let item 23
    let flag true
    let key %i32 7
    {body}
"##,
                definitions.join("\n")
            );
            typecheck_src_with_target(&src, CompileTarget::Llvm);
            assert_eq!(run_main_i32(&src), expected, "{src}");
        }
        let src = format!(
            r"#entry main
#target core
#no_prelude
{}
fn main %fn void i32 \void:
    let get %fn &i32 i32 key
    let key %i32 23
    get &key
",
            definitions.join("\n")
        );
        typecheck_src_with_target(&src, CompileTarget::Llvm);
        assert_eq!(run_main_i32(&src), 23, "{src}");
    }
}

fn with_key_overloads(outer_reverse: bool, key_reverse: bool, second: &str, body: &str) -> String {
    let mut defs = [r"fn key %fn &i32 i32 \v: *v", second];
    if key_reverse {
        defs.reverse();
    }
    program(outer_reverse, body).replace("fn main", &format!("{}\nfn main", defs.join("\n")))
}

#[test]
fn a_later_call_constrains_the_first_argument_despite_a_same_named_value() {
    for outer_reverse in [false, true] {
        for key_reverse in [false, true] {
            for (item, key, expected) in [("9", "false", 7), ("false", "9", 23)] {
                let src = with_key_overloads(
                    outer_reverse,
                    key_reverse,
                    r"fn key %fn &bool bool \v: *v",
                    &format!("let item {item}\n    let key {key}\n    pair read 7 key &item"),
                );
                typecheck_src_with_target(&src, CompileTarget::Llvm);
                assert_eq!(run_main_i32(&src), expected, "{src}");
            }
        }
    }
}

#[test]
fn an_annotation_on_either_argument_selects_both_result_overloads() {
    for outer_reverse in [false, true] {
        for key_reverse in [false, true] {
            for (expr, key, expected) in [
                ("pair %i32 read 7 key &item", "false", 7),
                ("pair read 7 %i32 key &item", "false", 7),
                ("pair %bool read 7 key &item", "9", 23),
                ("pair read 7 %bool key &item", "9", 23),
            ] {
                let src = with_key_overloads(
                    outer_reverse,
                    key_reverse,
                    r"fn key %fn &i32 bool \_: true",
                    &format!("let item 9\n    let key {key}\n    {expr}"),
                );
                typecheck_src_with_target(&src, CompileTarget::Llvm);
                assert_eq!(run_main_i32(&src), expected, "{src}");
            }
        }
    }
}

#[test]
fn a_later_ambiguous_call_cannot_use_the_type_of_a_same_named_value() {
    for outer_reverse in [false, true] {
        for key_reverse in [false, true] {
            for key in ["false", "9"] {
                let src = with_key_overloads(
                    outer_reverse,
                    key_reverse,
                    r"fn key %fn &i32 bool \_: true",
                    &format!("let item 9\n    let key {key}\n    pair read 7 key &item"),
                );
                let call = src.rfind("pair read 7 key &item").unwrap();
                for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
                    let ds = diagnostics_for_src_with_target(&src, target);
                    let errors: Vec<_> = ds.iter().filter(|d| d.severity == Severity::Error).collect();
                    assert_eq!(errors.len(), 1, "{src}\n{ds:#?}");
                    assert_eq!(
                        errors[0].code,
                        DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous),
                        "{src}\n{ds:#?}"
                    );
                    let error = errors[0];
                    let span = error.primary.span;
                    assert_eq!(span.start as usize, call + "pair ".len(), "{ds:#?}");
                    assert_eq!(&src[span.start as usize..span.end as usize], "read");
                    for (position, name) in [(call, "pair"), (call + "pair read 7 ".len(), "key")] {
                        assert!(error.secondary.iter().any(|label| {
                            let span = label.span;
                            span.start as usize == position
                                && &src[span.start as usize..span.end as usize] == name
                        }), "{ds:#?}");
                    }
                    for name in ["read", "key"] {
                        let count = error.secondary.iter().filter(|label| {
                            let span = label.span;
                            (span.start as usize) < call
                                && &src[span.start as usize..span.end as usize] == name
                        }).count();
                        assert_eq!(count, 2, "{ds:#?}");
                    }
                    assert!(error.helps.iter().any(|help| {
                        help.contains("%i32") && help.contains("%bool")
                    }), "{ds:#?}");
                }
            }
        }
    }
}

#[test]
fn linked_result_types_can_be_distinct_or_share_a_generic_parameter() {
    for reverse in [false, true] {
        let mut cross = [
            r"fn cross %fn i32 fn bool i32 \x\_: x",
            r"fn cross %fn bool fn i32 i32 \_\y: y",
        ];
        if reverse {
            cross.reverse();
        }
        for (name, defs, answers) in [
            ("cross", cross.join("\n"), [7, 9, 9, 7]),
            ("shared", r"fn shared <.T> %fn .T fn .T i32 \_\_: 31".into(), [31; 4]),
        ] {
            let src = with_key_overloads(
                reverse,
                reverse,
                r"fn key %fn &i32 bool \_: true",
                &format!("let item 9\n    let key false\n    {name} read 7 key &item"),
            ).replace("fn main", &format!("{defs}\nfn main"));
            for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
                let ds = diagnostics_for_src_with_target(&src, target);
                let errors = ds.iter().filter(|d| d.severity == Severity::Error).collect::<Vec<_>>();
                assert_eq!(errors.len(), 1, "{src}\n{ds:#?}");
                let error = errors[0];
                assert_eq!(error.code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous));
                assert_eq!(error.primary.span.start as usize, src.rfind("read").unwrap());
                assert!(error.secondary.iter().any(|label| {
                    label.span.start as usize == src.rfind("key &item").unwrap()
                }), "{src}\n{ds:#?}");
            }
            for (args, result) in [
                "%i32 read 7 key &item",
                "%bool read 7 key &item",
                "read 7 %i32 key &item",
                "read 7 %bool key &item",
            ].into_iter().zip(answers) {
                let fixed = src.replace("read 7 key &item", args);
                typecheck_src_with_target(&fixed, CompileTarget::Llvm);
                assert_eq!(run_main_i32(&fixed), result, "{fixed}");
            }
        }
    }
}

#[test]
fn partially_related_and_independent_overloads_keep_each_ambiguity() {
    for reverse in [false, true] {
        for independent in [false, true] {
            let mut defs = vec![
                r"fn choose %fn i32 fn i32 i32 \x\_: x",
                r"fn choose %fn bool fn bool i32 \_\_: 23",
                r"fn choose %fn i32 fn bool i32 \x\_: x",
            ];
            if independent {
                defs.push(r"fn choose %fn bool fn i32 i32 \_\x: x");
            }
            if reverse {
                defs.reverse();
            }
            for (expr, unresolved) in [
                ("choose read 7 key &item", &["read", "key"][..]),
                ("choose %i32 read 7 key &item", &["key"][..]),
                ("choose read 7 %bool key &item", &["read"][..]),
            ] {
                let src = with_key_overloads(
                    reverse,
                    reverse,
                    r"fn key %fn &i32 bool \_: true",
                    &format!("let item 9\n    let key false\n    {expr}"),
                ).replace("fn main", &format!("{}\nfn main", defs.join("\n")));
                for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
                    let ds = diagnostics_for_src_with_target(&src, target);
                    let errors = ds.iter().filter(|d| d.severity == Severity::Error).collect::<Vec<_>>();
                    assert_eq!(errors.len(), unresolved.len(), "{src}\n{ds:#?}");
                    for (error, name) in errors.iter().zip(unresolved) {
                        let span = error.primary.span;
                        assert_eq!(error.code, DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous));
                        assert_eq!(span.start as usize, src.rfind(*name).unwrap(), "{src}\n{ds:#?}");
                        assert_eq!(&src[span.start as usize..span.end as usize], *name);
                    }
                }
            }
        }
    }
}

#[test]
fn shared_generic_parameters_exclude_an_inconsistent_operand_boundary() {
    for reverse in [false, true] {
        let mut defs = [
            r"fn key %fn bool i32 \x: if x 7 3",
            r"fn key %fn i32 i32 \x: x",
        ];
        if reverse {
            defs.reverse();
        }
        let src = format!(
            r"#entry main
#target core
#no_prelude
{}
fn same <.T> %fn .T fn .T bool \_\_: true
fn main %fn void i32 \void:
    let key true
    if same key key 9 42 0
",
            defs.join("\n")
        );
        typecheck_src_with_target(&src, CompileTarget::Llvm);
        assert_eq!(run_main_i32(&src), 42, "{src}");
    }
}

#[test]
fn deep_overloads_share_operand_boundaries_before_and_after_the_name() {
    const DEPTH: usize = 36;
    let heads = "pick ".repeat(DEPTH);
    let tails = "1 true ".repeat(DEPTH / 2);
    for reverse in [false, true] {
        let mut defs = [
            r"fn pick %fn i32 fn i32 i32 \x\_: x",
            r"fn pick %fn i32 fn bool i32 \x\_: x",
        ];
        if reverse {
            defs.reverse();
        }
        for body in [
            format!("{heads}key 42 {tails}"),
            format!("left key {heads}42 {tails}5"),
            format!("{heads}right fetch fetch &item {tails}"),
        ] {
            let src = format!(
                r"#entry main
#target core
#no_prelude
{}
fn key %fn i32 i32 \v: v
fn fetch %fn &i32 i32 \p: *p
fn left %fn i32 fn i32 i32 \a\_: a
fn right %fn i32 fn i32 i32 \_\b: b
fn main %fn void i32 \void:
    let key 7
    let fetch 7
    let item 42
    {body}
",
                defs.join("\n")
            );
            typecheck_src_with_target(&src, CompileTarget::Llvm);
            assert_eq!(run_main_i32(&src), 42, "{src}");
        }
    }
}

#[test]
fn a_local_function_value_keeps_its_own_signature_inside_a_call() {
    let src = r"#entry main
#target core
#no_prelude
fn key %fn i32 i32 \_: 3
fn replacement %fn i32 i32 \_: 19
fn wrap %fn i32 i32 \v: v
fn main %fn void i32 \void:
    let key %fn i32 i32 @replacement
    wrap key 7
";
    typecheck_src_with_target(src, CompileTarget::Llvm);
    assert_eq!(run_main_i32(src), 19);
}

#[test]
fn a_qualified_function_reference_bypasses_the_local_binding() {
    let src = r#"#entry main
#target core
#no_prelude
#import "core/math/i32/arith" as arithmetic
fn main %fn void i32 \void:
    let add 9
    let sum %fn i32 fn i32 i32 @arithmetic::add
    sum add 8
"#;
    typecheck_src_with_target(src, CompileTarget::Llvm);
    assert_eq!(run_main_i32(src), 17);
}

#[test]
fn a_name_with_two_valid_operand_boundaries_requires_disambiguation() {
    for (body, marker, code) in [
        ("right key key 1", "right ", TypeDiagnosticCode::OverloadAmbiguous),
        ("let get @key\n    0", "let get @", TypeDiagnosticCode::FunctionRefRequiresCallable),
    ] {
        let src = format!(
            r"#entry main
#target core
#no_prelude
fn key %fn i32 i32 \v: v
fn right %fn i32 fn i32 i32 \_\b: b
fn main %fn void i32 \void:
    let key 7
    {body}
"
        );
        let at = src.rfind(marker).unwrap() + marker.len();
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            let ds = diagnostics_for_src_with_target(&src, target);
            let errors: Vec<_> = ds.iter().filter(|d| d.severity == Severity::Error).collect();
            assert_eq!(errors.len(), 1, "{src}\n{ds:#?}");
            assert_eq!(errors[0].code, DiagnosticCode::Type(code), "{src}");
            assert_eq!(errors[0].primary.span.start as usize, at, "{src}");
        }
    }
}

#[test]
fn positional_operands_and_marked_blocks_receive_the_same_expected_type() {
    for reverse in [false, true] {
        for expr in [
            "if source source source",
            "if:\n        source\n        source\n        source",
            "if:\n        cond: source\n        then: source\n        else: source",
        ] {
            for (body, expected) in [
                (expr.to_owned(), 17),
                (format!("let flag %bool {expr}\n    if flag 71 23"), 23),
                (format!("let mut slot 0\n    set slot {expr}\n    slot"), 17),
                (format!("let mut slot true\n    set slot {expr}\n    if slot 71 23"), 23),
            ] {
                let src = conditional_program(reverse, r"fn source %fn void bool \void: false", &body);
                typecheck_src_with_target(&src, CompileTarget::Llvm);
                assert_eq!(run_main_i32(&src), expected, "{src}");
            }
        }
    }
}

#[test]
fn the_result_of_a_generic_call_constrains_its_first_argument() {
    for reverse in [false, true] {
        for (body, expected) in [
            ("first source source", 17),
            ("let flag %bool first source source\n    if flag 71 23", 23),
        ] {
            let src = conditional_program(reverse, r"fn source %fn void bool \void: false", body)
                .replace("fn main", "fn first <.T> %fn .T fn .T .T \\x\\_: x\nfn main");
            typecheck_src_with_target(&src, CompileTarget::Llvm);
            assert_eq!(run_main_i32(&src), expected, "{src}");
        }
    }
}

#[test]
fn a_block_argument_observes_its_consumer_even_when_the_outer_expression_returns_unit() {
    for (value, expected) in [
        ("if true some 7 none", 7),
        ("if true:\n        then: some 7\n        else: none", 7),
        ("if false:\n        then: some 7\n        else: none", 0),
        ("if true:\n        then: none\n        else: some 7", 0),
    ] {
        let body = value.replace('\n', "\n        ");
        let src = format!(
            r#"#entry main
#target core
#no_prelude
#import "core/option" as *
fn main %fn void i32 \void:
    let mut slot %Option i32 none
    if true:
        then:
            set slot {body}
        else: unit
    unwrap_or slot 0
"#
        );
        typecheck_src_with_target(&src, CompileTarget::Llvm);
        assert_eq!(run_main_i32(&src), expected, "{src}");
    }
}

#[test]
fn assignment_passes_the_slot_type_through_nested_calls() {
    for reverse in [false, true] {
        for (expr, expected) in [
            ("if false read 5 read 7", 7),
            ("if false:\n        then: read 5\n        else: read 7", 7),
            ("identity read 5", 5),
            ("identity if true:\n        then: read 3\n        else: read 11", 3),
        ] {
            for (value, result, initial) in [
                ("slot", expected, "0"),
                ("if slot 23 0", 23, "false"),
            ] {
                let src = program(
                    reverse,
                    &format!("let mut slot {initial}\n    set slot {expr}\n    {value}"),
                );
                typecheck_src_with_target(&src, CompileTarget::Llvm);
                assert_eq!(run_main_i32(&src), result, "{src}");
            }
        }
    }
}

#[test]
fn result_context_outweighs_a_conflicting_later_branch_inline_and_in_a_block() {
    for reverse in [false, true] {
        for expr in [
            "if true read 7 false",
            "if true:\n        then: read 7\n        else: false",
        ] {
            for body in [
                expr.to_owned(),
                format!("let x %i32 {expr}\n    x"),
                format!("given {expr}"),
                format!("let x given {expr}\n    x"),
            ] {
                let src = program(reverse, &body);
                for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
                    let ds = diagnostics_for_src_with_target(&src, target);
                    let errors: Vec<_> = ds.iter().filter(|d| d.severity == Severity::Error).collect();
                    assert_eq!(errors.len(), 1, "{src}\n{ds:#?}");
                    let error = errors[0];
                    assert_eq!(
                        error.code,
                        DiagnosticCode::Type(TypeDiagnosticCode::IfBranchesMismatch),
                        "{src}\n{ds:#?}"
                    );
                    let primary = error.primary.span;
                    let secondary = error.secondary[0].span;
                    assert_eq!(&src[primary.start as usize..primary.end as usize], "false");
                    assert_eq!(&src[secondary.start as usize..secondary.end as usize], "read");
                }
            }
        }
    }
}

#[test]
fn discarded_later_value_constrains_the_first_branch_to_unit() {
    for reverse in [false, true] {
        let src = conditional_program(
            reverse,
            r"fn source %fn void unit \void: 0;",
            "let x if true:\n        then: source\n        else:\n            7;\n    0",
        );
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            typecheck_src_with_target(&src, target);
        }
    }
}

#[test]
fn a_later_block_must_not_resolve_a_local_name_in_the_outer_scope() {
    for reverse in [false, true] {
        for body in [
            "let x if true:\n        then: source\n        else: source\n    0",
            "let flag 1\n    let x if true:\n        then: source\n        else:\n            let flag source\n            flag\n    0",
        ] {
            let src = conditional_program(reverse, r"fn source %fn void bool \void: false", body);
            let then = src.find("then: source").unwrap() + "then: ".len();
            for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
                let ds = diagnostics_for_src_with_target(&src, target);
                assert!(
                    ds.iter().any(|d| {
                        d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)
                            && d.primary.span.start as usize == then
                    }),
                    "{src}\n{ds:#?}"
                );
            }
        }
    }
}

#[test]
fn a_later_block_cannot_override_an_explicit_branch_ascription() {
    for reverse in [false, true] {
        let src = conditional_program(
            reverse,
            r"fn source %fn void bool \void: false",
            "let x if true:\n        then: %bool source\n        else: 1\n    0",
        );
        for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
            let ds = diagnostics_for_src_with_target(&src, target);
            let errors: Vec<_> = ds.iter().filter(|d| d.severity == Severity::Error).collect();
            assert_eq!(errors.len(), 1, "{src}\n{ds:#?}");
            assert_eq!(errors[0].code, DiagnosticCode::Type(TypeDiagnosticCode::IfBranchesMismatch));
            let span = errors[0].primary.span;
            assert_eq!(&src[span.start as usize..span.end as usize], "1");
        }
    }
}

#[test]
fn prefix_and_pipe_use_the_same_later_value_to_choose_a_nested_call() {
    for reverse in [false, true] {
        for (expr, expected) in [
            ("pair read 7 true", 23),
            ("pair read 7 42", 7),
            ("pair read 7 identity true", 23),
            ("pair read 7 block:\n        identity true", 23),
            ("pair read 7 block:\n        42", 7),
            ("pair identity read 7 42", 7),
            ("read 7 |> pair 42", 7),
            ("let flag true\n    pair read 7 flag", 23),
            ("pair identity read 7 given 42", 7),
            ("pair read 7 given 42", 7),
            ("pair identity read 7 identity true", 23),
            ("pair read 7 %i32 42", 7),
            ("pair read 7 %bool true", 23),
            ("pair read 7 number", 7),
            ("pair read 7 given number", 7),
            ("pair read 7 given given number", 7),
            ("pair read 7 identity given number", 7),
            ("pair read 7 identity identity true", 23),
            ("pair read 7 given %i32 number", 7),
            ("pair read 7 pair 8 given number", 7),
            ("read 7 |> pair given 42", 7),
            ("read 7 |> pair identity true", 23),
        ] {
            assert_eq!(run_main_i32(&program(reverse, expr)), expected, "{expr}");
        }
    }
}

#[test]
fn a_type_shared_by_the_first_and_last_parameters_crosses_intermediate_calls() {
    let defs = r"fn select <.T> %fn bool fn .T fn i32 fn .T .T \_\value\_\_: value";
    for expr in [
        "select true read 7 8 9",
        "select true identity read 7 8 9",
        "select true read 7 given 8 given 9",
        "select true read 7 given 8 9",
    ] {
        let src = program(false, &format!("let n {expr}\n    given n"))
            .replace("fn main", &format!("{defs}\nfn main"));
        assert_eq!(run_main_i32(&src), 7, "{expr}");
    }
    let src = program(false, "let n choose read 7 @given 9\n    given n").replace(
        "fn main",
        "fn choose <.T> %fn .T fn fn i32 i32 fn .T .T \\x\\_\\_: x\nfn main",
    );
    assert_eq!(run_main_i32(&src), 7);
}

#[test]
fn a_character_needs_its_own_type_before_it_can_decide_a_prior_call() {
    let src = program(false, "pick read 7 'a'").replace(
        "fn main",
        r"fn pick %fn bool fn i32 i32 \_\_: 23
fn pick %fn i32 fn u8 i32 \x\_: x
fn main",
    );
    let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
    assert!(
        ds.iter()
            .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)),
        "{ds:#?}"
    );
    assert_eq!(run_main_i32(&src.replace("'a'", "%u8 'a'")), 7);
    assert_eq!(run_main_i32(&src.replace("'a'", "%i32 'a'")), 23);
}

#[test]
fn equivalent_calls_preserve_the_definition_type_arguments_and_effect() {
    use nepl_core::ast::Effect;
    use nepl_core::hir::{FuncRef, HirBody, HirExprKind};

    let src = r"#entry main
#target core
#no_prelude
fn read %fn i32 bool \_: true
fn read %impure fn i32 i32 \x: x
fn given %impure fn i32 i32 \x: x
fn keep <.T> %fn .T fn .T .T \x\_: x
fn main %impure fn void i32 \void:
    let a keep read 7 given 42
    let b keep read 7 given 42
    let c read 7 |> keep given 42
    c
";
    let checked = typecheck_src_with_target(src, CompileTarget::Wasm);
    let functions = checked.module.as_ref().unwrap().functions.as_slice();
    let main = functions.iter().find(|f| f.origin_name == "main").unwrap();
    let HirBody::Block(block) = &main.body else {
        panic!("expected a block");
    };
    let int = checked.types.i32();
    let mut calls = Vec::new();
    for line in &block.lines[..3] {
        let HirExprKind::Let { value, .. } = &line.expr.kind else {
            panic!("expected a binding");
        };
        let HirExprKind::Call { args, .. } = &value.kind else {
            panic!("expected a direct call");
        };
        assert_eq!(args.len(), 2);
        for (expr, name, effect, expected) in [
            (&**value, "keep", Effect::Pure, vec![int]),
            (&args[0], "read", Effect::Impure, vec![]),
            (&args[1], "given", Effect::Impure, vec![]),
        ] {
            let HirExprKind::Call {
                callee: FuncRef::User(symbol, types, id),
                ..
            } = &expr.kind
            else {
                panic!("expected a direct {name} call");
            };
            let definition = functions.iter().find(|f| f.name == *symbol).unwrap();
            assert_eq!(definition.origin_name, name);
            assert_eq!(definition.effect, effect);
            assert!(checked.types.same_type(expr.ty, int));
            assert_eq!(types, &expected);
            calls.push((symbol, id));
        }
    }
    assert_eq!(calls[..3], calls[3..6]);
    assert_eq!(calls[..3], calls[6..]);
}

#[test]
fn unrelated_values_and_later_statements_cannot_solve_a_nested_overload() {
    for expression in [
        "ignore read 7 42",
        "let x read 7\n    pair x 42",
        "let x read 7\n    42",
        "ignore read 7 given 42",
    ] {
        let src = program(false, expression).replace(
            "fn main",
            "fn ignore <.A, .B> %fn .A fn .B i32 \\_\\_: 0\nfn main",
        );
        let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
        assert!(
            ds.iter()
                .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)),
            "{src}\n{ds:#?}"
        );
    }
}

#[test]
fn an_inner_ascription_keeps_priority_over_a_later_argument() {
    let src = program(false, "pair %bool read 7 42");
    let ds = diagnostics_for_src_with_target(&src, CompileTarget::Wasm);
    assert!(
        ds.iter()
            .any(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch)),
        "{src}\n{ds:#?}"
    );
}

#[test]
fn vec_push_determines_the_element_of_an_empty_input() {
    for expr in [
        "unwrap_ok push unwrap_ok new 42",
        "%Vec . unwrap_ok push unwrap_ok new 42",
        "%Vec . unwrap_ok push unwrap_ok with_capacity 1 42",
        "%Vec . new |> unwrap_ok |> push 42 |> unwrap_ok",
    ] {
        let src = format!(
            r#"#entry main
#target std
#no_prelude
#import "alloc/collections/vec" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let items {expr}
    let n len &items
    free items
    n
"#
        );
        assert_eq!(harness::run_main_wasi_i32(&src), 1, "{expr}");
    }
}

#[test]
fn final_nullary_call_is_independent_of_import_order() {
    for reversed in [false, true] {
        let mut defs = [
            r#"#import "core/math/i32/arith" as {add as seed}"#,
            r"fn seed %fn void Data \void: Data 42",
        ];
        if reversed {
            defs.reverse();
        }
        for expr in ["value seed", "value %Data seed", "seed |> value", "seed 40 2"] {
            let src = format!(
                r"#entry main
#target core
#no_prelude
struct Data:
    id %i32
{}
fn value %fn Data i32 \x: x.id
fn main %fn void i32 \void:
    {expr}
",
                defs.join("\n"),
            );
            assert_eq!(run_main_i32(&src), 42, "{src}");
        }
    }
}

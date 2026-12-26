use super::*;

const LAYOUT: &str = r#"
fn size_of <.T> %fn void i32 \void:
    #intrinsic "size_of" <.T> ()
fn align_of <.T> %fn void i32 \void:
    #intrinsic "align_of" <.T> ()
"#;

fn unresolved(src: &str, at: &str) -> Diagnostic {
    let ds = errors(src);
    assert_eq!(ds.len(), 1, "{src}\n{ds:#?}");
    let error = ds.into_iter().next().unwrap();
    assert_eq!(
        error.code,
        DiagnosticCode::Type(TypeDiagnosticCode::GenericTypeArgsUnresolved),
        "{src}\n{error:#?}"
    );
    let span = error.primary.span;
    assert_eq!(
        &src[span.start as usize..span.end as usize],
        at,
        "{src}\n{error:#?}"
    );
    assert!(
        !error.message.contains("var_") && !error.message.contains("__"),
        "{error:#?}"
    );
    assert!(!error.helps.is_empty(), "{error:#?}");
    error
}

#[test]
fn result_annotation_only_supplies_the_type_missing_from_the_argument() {
    let defs = r"enum Either<.T, .E>:
    Left %.T
    Right %.E
fn make <.T, .E> %fn .T Either .T .E \x: Either::Left x";
    let src = program(
        defs,
        r"let item %Either . bool make 42
    match item:
        Either::Left n: n
        Either::Right _: 0",
    );
    assert_eq!(run_main_i32(&src), 42);
    unresolved(&src.replace(". bool", ". ."), ".");
    let error = unresolved(&src.replace(". bool", ". Missing"), "make");
    assert!(error.message.contains("Missing"), "{error:#?}");
    let error = unresolved(&program(defs, "let item make 42\n    0"), "make");
    assert!(
        error.helps.iter().any(|h| h.contains("result")),
        "{error:#?}"
    );
}

#[test]
fn hidden_type_arguments_cannot_be_inferred_from_a_fixed_result_or_function_type() {
    let defs = format!("{LAYOUT}\nfn width <.T> %fn void i32 \\void: size_of %.T");
    for body in [
        "width",
        "%i32 width",
        "width %i64",
        "let f %fn void i32 @width\n    f",
    ] {
        let error = unresolved(&program(&defs, body), "width");
        assert!(
            error
                .helps
                .iter()
                .any(|h| h.contains("parameter") && h.contains("result")),
            "{error:#?}"
        );
        assert!(error.helps.iter().all(|h| !h.contains("%fn")), "{error:#?}");
    }
    let error = unresolved(
        &program(r"fn id <.T> %fn .T .T \x: x", "let f @id\n    0"),
        "id",
    );
    assert!(error.helps.iter().any(|h| h.contains("%fn")), "{error:#?}");
}

#[test]
fn an_argument_annotation_can_specialize_a_call_whose_result_is_fixed() {
    let defs = format!(
        r"{TYPES}
fn count <.T> %fn Maybe .T i32 \item:
    match item:
        Maybe::Some _: 1
        Maybe::None: 0"
    );
    let error = unresolved(&program(&defs, "count Maybe::None"), "count");
    assert!(
        error.helps.iter().any(|h| h.contains("argument")),
        "{error:#?}"
    );
    assert_eq!(
        run_main_i32(&program(&defs, "count %Maybe . Maybe::Some 1")),
        1
    );
    assert_eq!(
        run_main_i32(&program(&defs, "count %Maybe i64 Maybe::None")),
        0
    );
}

#[test]
fn layout_queries_require_a_known_type_at_the_query_site() {
    let defs = format!("{LAYOUT}\n{TYPES}");
    for name in ["size_of", "align_of"] {
        let error = unresolved(&program(&defs, name), name);
        assert!(
            error.helps.iter().any(|h| h.contains(&format!("{name} %"))),
            "{error:#?}"
        );
        for arg in [".", ".Fresh", "Unknown", "T"] {
            let error = unresolved(&program(&defs, &format!("{name} %{arg}")), arg);
            assert!(error.message.contains(name), "{error:#?}");
        }
        for ty in ["Maybe .", "Duo i32 .", "fn . i32", "&."] {
            unresolved(&program(&defs, &format!("{name} %{ty}")), ".");
        }
        let src = program(&defs, &format!("let n {name} %.X\n    let x %.X 7\n    n"));
        unresolved(&src, ".X");
        let src = program(&defs, &format!("{name} %.X;\n    let x %.X 7\n    0"));
        unresolved(&src, ".X");
        let src = program(&defs, &format!("let x %.X 7\n    {name} %.X"));
        assert_eq!(run_main_i32(&src), 4);
    }
}

#[test]
fn layout_function_values_take_the_query_type_at_the_reference() {
    for name in ["size_of", "align_of"] {
        let src = program(LAYOUT, &format!("let f %fn void i32 @{name}\n    f"));
        let error = unresolved(&src, name);
        assert!(
            error
                .helps
                .iter()
                .any(|h| h.contains(&format!("@{name} %"))),
            "{error:#?}"
        );
        let call = |ty| program(LAYOUT, &format!("let f %fn void i32 @{name} %{ty}\n    f"));
        assert_eq!(run_main_i32(&call("i64")), 8);
        unresolved(&call("Unknown"), "Unknown");
    }
}

#[test]
fn aggregate_declarations_only_bind_their_own_type_parameters() {
    let defs = format!(
        r"{LAYOUT}
struct Unbound:
    value %.
struct Wrong<.T>:
    value %.Other
enum Variant<.T>:
    Value %.Other
struct First:
    field %Last
struct Last:
    item %i64"
    );
    for ty in ["Unbound", "Wrong i64", "Variant i32"] {
        unresolved(&program(&defs, &format!("size_of %{ty}")), ty);
    }
    assert_eq!(run_main_i32(&program(&defs, "size_of %First")), 8);
}

#[test]
fn a_parameter_and_a_named_type_with_the_same_spelling_are_distinct() {
    let defs = format!("{LAYOUT}\nfn width <.T> %fn .T i32 \\_: size_of %T");
    let error = unresolved(&program(&defs, "width 1"), "T");
    assert!(error.helps.iter().any(|h| h.contains(".T")), "{error:#?}");
    let defs = format!("{defs}\nstruct T:\n    wide %i64");
    assert_eq!(run_main_i32(&program(&defs, "width 1")), 8);
}

#[test]
fn unresolved_named_types_do_not_acquire_a_default_layout() {
    let defs = format!("{LAYOUT}\n{TYPES}\nstruct Record:\n    field %Missing");
    for ty in [
        "Missing",
        "Maybe Missing",
        "Record",
        "fn Missing i32",
        "&Missing",
    ] {
        let src = program(&defs, &format!("size_of %{ty}"));
        let error = unresolved(&src, ty);
        assert!(error.message.contains("Missing"), "{error:#?}");
    }
}

#[test]
fn layout_intrinsics_also_require_exactly_one_known_type_and_no_values() {
    for name in ["size_of", "align_of"] {
        for ty in [".", ".Unknown", "Missing"] {
            let src = program("", &format!(r#"#intrinsic "{name}" <{ty}> ()"#));
            unresolved(&src, ty);
        }
        for types in ["", "i32, i64"] {
            let src = program("", &format!(r#"#intrinsic "{name}" <{types}> ()"#));
            assert_type_error(&src, TypeDiagnosticCode::IntrinsicTypeArgArityMismatch);
        }
        let src = program("", &format!(r#"#intrinsic "{name}" <i32> (0)"#));
        assert_type_error(&src, TypeDiagnosticCode::IntrinsicArgArityMismatch);
    }
}

#[test]
fn declared_parameters_and_previously_resolved_names_have_layouts() {
    let defs = format!(
        r"{LAYOUT}
fn width <.T> %fn .T i32 \_:
    let n size_of %.T
    n
struct T:
    field %i64
struct Wrapper<.T>:
    field %.T"
    );
    for (call, expected) in [
        ("width 7", 4),
        ("size_of %T", 8),
        ("size_of %Wrapper i64", 8),
        ("size_of %u32", 4),
        ("align_of %u64", 8),
        ("size_of %f64", 8),
        ("size_of %Wrapper Wrapper i64", 8),
    ] {
        assert_eq!(run_main_i32(&program(&defs, call)), expected, "{call}");
    }
}

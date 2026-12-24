use super::*;

#[test]
fn local_generic_calls_infer_each_type_independently() {
    let body = r"fn id <.T> %fn .T .T \x: x
    let b id true
    if b id 11 0";
    assert_eq!(run_main_i32(&program("", body)), 11);
}

#[test]
fn local_declarations_with_the_same_name_do_not_share_code_or_labels() {
    let defs = r"fn left %fn void i32 \void:
    fn value <.T> %fn .T i32 \_: 7
    value false
fn right %fn void i32 \void:
    fn value <.T> %fn .T i32 \_: 3
    value true";
    let src = program(defs, "match left:\n        7: right\n        _: 0");
    assert_eq!(run_main_i32(&src), 3);
}

#[test]
fn local_signatures_do_not_install_labels_in_the_parent() {
    let body = r"fn constant %fn void .Local \void: 7
    let b %.Local true
    if b constant 0";
    assert_eq!(run_main_i32(&program("", body)), 7);
}

#[test]
fn nested_generic_captures_the_value_and_its_outer_type() {
    let defs = r"fn outer <.T> %fn .T .T \x:
    fn inner <.U> %fn .U .T \_: x
    inner true";
    assert_eq!(run_main_i32(&program(defs, "if outer true outer 12 0")), 12);
}

#[test]
fn inner_binders_shadow_the_spelling_but_not_the_identity() {
    let defs = r"fn outer <.T> %fn .T .T \x:
    fn inner <.T> %fn .T .T \y: y
    let flag inner true
    let a %.T x
    if flag a a";
    assert_eq!(run_main_i32(&program(defs, "outer 5")), 5);
    let wrong = defs.replace(r"\y: y", r"\y: x");
    assert_type_error(
        &program(&wrong, "outer 5"),
        TypeDiagnosticCode::ReturnTypeMismatch,
    );
}

#[test]
fn lifted_signature_preserves_outer_types_not_present_in_value_captures() {
    let defs = r"fn outer <.T> %fn .T .T \x:
    fn inner <.U> %fn .U fn .T .T \_\v: v
    inner false x";
    assert_eq!(run_main_i32(&program(defs, "outer 9")), 9);
}

#[test]
fn nested_functions_require_their_own_trait_bounds() {
    let defs = r"trait Show:
    fn show %fn Self i32 \x: x
impl Show for i32:
    fn show %fn i32 i32 \x: x";
    let body = r"fn use_show <.T: Show> %fn .T i32 \x: Show::show x
    use_show 7";
    assert_eq!(run_main_i32(&program(defs, body)), 7);
    assert_type_error(
        &program(defs, &body.replace("use_show 7", "use_show true")),
        TypeDiagnosticCode::TraitBoundUnsatisfied,
    );
}

#[test]
fn nested_signature_inherits_a_local_label_declared_before_it() {
    let src = program(
        "",
        r"let earlier %.K 5
    fn invalid %fn void .K \void: true
    earlier",
    );
    assert_type_error(&src, TypeDiagnosticCode::ReturnTypeMismatch);
}

#[test]
fn nested_body_inherits_a_local_label_declared_before_it() {
    let src = program(
        "",
        r"let earlier %.K 5
    fn invalid %fn void bool \void:
        let v %.K true
        v
    earlier",
    );
    assert_type_error(&src, TypeDiagnosticCode::AnnotationMismatch);
}

#[test]
fn inherited_trait_bound_is_available_inside_nested_body() {
    let defs = r"trait Show:
    fn show %fn Self i32 \x: x
impl Show for i32:
    fn show %fn i32 i32 \x: x
fn outer <.T: Show> %fn .T i32 \x:
    fn inner <.U> %fn .U i32 \_: Show::show x
    inner true";
    assert_eq!(run_main_i32(&program(defs, "outer 13")), 13);
}

#[test]
fn type_arguments_are_independent_across_three_lexical_levels() {
    let defs = r"fn outer <.T> %fn .T .T \x:
    fn middle <.U> %fn .T fn .U .T \a\b:
        fn inner <.V> %fn .V fn .U .T \_\_: a
        inner 1 b
    middle x true";
    assert_eq!(run_main_i32(&program(defs, "outer 17")), 17);
}

#[test]
fn a_shadow_at_the_call_site_cannot_replace_a_capture() {
    let src = program(
        "",
        r"let original 41
    fn read <.T> %fn .T i32 \_: original
    block:
        let original 5
        read true",
    );
    assert_eq!(run_main_i32(&src), 41);
}

#[test]
fn a_nested_call_transports_the_original_value_past_a_same_named_parameter() {
    let src = program(
        "",
        r"let x 37
    fn read <.T> %fn .T i32 \_: x
    fn call <.U> %fn .U i32 \x: read x
    call 5",
    );
    assert_eq!(run_main_i32(&src), 37);
}

#[test]
fn sibling_functions_forward_captures_through_forward_calls() {
    let src = program(
        "",
        r"let original 53
    fn call <.U> %fn .U i32 \a: read a
    fn read <.T> %fn .T i32 \_: original
    call true",
    );
    assert_eq!(run_main_i32(&src), 53);
}

#[test]
fn a_grandchild_can_use_an_outer_type_and_value() {
    let src = program(
        r"fn outer <.T> %fn .T .T \x:
    fn middle <.U> %fn .U .T \a:
        fn read <.V> %fn .V .T \_: x
        read a
    middle true",
        "outer 29",
    );
    assert_eq!(run_main_i32(&src), 29);
}

#[test]
fn a_later_local_label_cannot_change_the_signature_of_a_previous_function() {
    let src = program(
        "",
        r"fn valid %fn void .K \void: true
    let later %.K 7
    if valid later 1",
    );
    assert_eq!(run_main_i32(&src), 7);
}

#[test]
fn an_explicit_parameter_shadows_a_preceding_type_label() {
    let src = program(
        "",
        r"let earlier %.K 7
    fn read <.K> %fn .K .K \x: x
    if read true earlier 0",
    );
    assert_eq!(run_main_i32(&src), 7);
}

#[test]
fn a_forward_call_cannot_contradict_the_type_in_scope_at_the_definition() {
    let src = program(
        "",
        r"let result %bool read true
    let earlier %.K 7
    fn read %fn .K .K \x: x
    if result earlier 0",
    );
    assert_type_error(&src, TypeDiagnosticCode::AnnotationMismatch);
}

#[test]
fn mutual_recursion_transports_a_capture_only_once() {
    let src = program(
        "",
        r"let x 31
    fn first <.A> %fn .A i32 \a: second a true
    fn second <.B> %fn .B fn bool i32 \b\stop: if stop x first b
    first 7",
    );
    assert_eq!(run_main_i32(&src), 31);
}

#[test]
fn captures_are_selected_after_overload_resolution() {
    let src = program(
        "",
        r"let x 21
    fn choose %fn bool i32 \_: x
    fn choose %fn i32 i32 \v: v
    fn no_capture %fn i32 i32 \v: choose v
    let f @no_capture
    f 8",
    );
    assert_eq!(run_main_i32(&src), 8);
}

#[test]
fn a_non_capturing_generic_function_value_can_be_specialized() {
    let src = program(
        "",
        r"fn id <.T> %fn .T .T \v: v
    let f %fn i32 i32 @id<i32>
    f 19",
    );
    assert_eq!(run_main_i32(&src), 19);
}

#[test]
fn a_function_value_cannot_hide_a_transitive_capture() {
    let src = program(
        "",
        r"let x 21
    fn read %fn bool i32 \_: x
    fn forward %fn bool i32 \b: read b
    let f @forward
    f true",
    );
    assert_type_error(&src, TypeDiagnosticCode::FunctionValueCapturingUnsupported);
}

#[test]
fn a_local_shadow_does_not_hide_a_capture_in_the_other_branch() {
    let src = program(
        "",
        r"let x 21
    fn read %fn bool i32 \b:
        if:
            cond b
            then:
                let x 6
                x
            else x
    read false",
    );
    assert_eq!(run_main_i32(&src), 21);
    assert_eq!(run_main_i32(&src.replace("read false", "read true")), 6);
}

#[test]
fn nested_binding_can_shadow_a_capture_with_another_type() {
    let src = program(
        "",
        r"let x 21
    fn read %fn void i32 \void: x
    fn call %fn bool i32 \x: if x read 3
    call true",
    );
    assert_eq!(run_main_i32(&src), 21);
}

#[test]
fn match_bindings_can_shadow_an_outer_capture() {
    let src = program(
        TYPES,
        r"let x 22
    fn read %fn void i32 \void: x
    match Maybe::Some true:
        Maybe::Some x: if x read 0
        Maybe::None: 2",
    );
    assert_eq!(run_main_i32(&src), 22);
}

#[test]
fn a_capture_reads_the_current_value_at_each_direct_call() {
    let src = program(
        "",
        r"let mut x 3
    fn read %fn void i32 \void: x
    let _ read
    set x 26
    read",
    );
    assert_eq!(run_main_i32(&src), 26);
}

#[test]
fn assigning_to_an_outer_variable_cannot_silently_write_to_a_private_copy() {
    let src = program(
        "",
        r"let mut x 1
    fn write %fn i32 unit \v: set x v
    write 2
    x",
    );
    assert_type_error(&src, TypeDiagnosticCode::MutationImmutable);
}

#[test]
fn a_shadowed_mutable_binding_uses_its_own_storage() {
    let src = program(
        "",
        r"let x 21
    fn read %fn void i32 \void: x
    block:
        let mut x 4
        set x 7
        x",
    );
    assert_eq!(run_main_i32(&src), 7);
}

#[test]
fn a_local_generic_function_value_infers_type_arguments_from_context() {
    let src = program(
        "",
        r"fn id <.T> %fn .T .T \v: v
    let f %fn i32 i32 @id
    f 19",
    );
    assert_eq!(run_main_i32(&src), 19);
}

#[test]
fn a_function_value_inside_a_generic_parent_keeps_the_parent_type() {
    let src = program(
        r"fn outer <.T> %fn .T .T \x:
    fn identity %fn .T .T \v: v
    let f %fn .T .T @identity
    f x",
        "if outer true outer 32 0",
    );
    assert_eq!(run_main_i32(&src), 32);
}

#[test]
fn the_return_diagnostic_distinguishes_two_parameters_with_identical_names() {
    let src = program(
        r"fn outer <.T> %fn .T .T \x:
    fn bad <.T> %fn .T .T \_: x
    x",
        "outer 4",
    );
    let diagnostics = errors(&src);
    let d = diagnostics
        .iter()
        .find(|d| d.code == DiagnosticCode::Type(TypeDiagnosticCode::ReturnTypeMismatch))
        .unwrap();
    for (at, _) in src.match_indices("<.T>") {
        assert!(
            d.secondary
                .iter()
                .any(|label| { (at..at + 4).contains(&(label.span.start as usize)) }),
            "{d:?}"
        );
    }
    assert!(d.message.contains("different type parameter"), "{d:?}");
}

#[test]
fn implicit_higher_order_call_rejects_the_actual_capturing_declaration() {
    let src = program(
        r"fn apply %fn i32 fn (fn i32 i32) i32 \v\f: f v",
        r"let x 21
    fn read %fn i32 i32 \_: x
    apply 7 read",
    );
    assert_type_error(&src, TypeDiagnosticCode::FunctionValueCapturingUnsupported);
}

#[test]
fn same_name_in_a_different_arm_does_not_count_as_a_capture() {
    let src = program(
        TYPES,
        r"let x 22
    fn read %fn Maybe i32 i32 \value:
        match value:
            Maybe::Some x: x
            Maybe::None: 0
    let f @read
    f Maybe::Some 9",
    );
    assert_eq!(run_main_i32(&src), 9);
}

#[test]
fn two_function_values_instantiate_the_same_declaration_independently() {
    let defs = r"fn id <.T> %fn .T .T \x: x";
    let body = r"let a %fn bool bool @id
    let b %fn i32 i32 @id
    if a true b 12 0";
    assert_eq!(run_main_i32(&program(defs, body)), 12);
}

#[test]
fn generic_function_values_require_an_unambiguous_instantiation() {
    for body in ["let f @id\n    0", "let f @id\n    f 7", "let f %fn . . @id\n    f 7"] {
        let src = program(r"fn id <.T> %fn .T .T \x: x", body);
        assert_type_error(&src, TypeDiagnosticCode::GenericTypeArgsUnresolved);
    }
}

#[test]
fn a_function_value_cannot_bypass_its_trait_bounds() {
    let defs = r"trait Show:
    fn show %fn Self i32 \x: x
impl Show for i32:
    fn show %fn i32 i32 \x: x
fn display <.T: Show> %fn .T i32 \x: Show::show x";
    let body = "let f %fn i32 i32 @display\n    f 7";
    assert_eq!(run_main_i32(&program(defs, body)), 7);
    let invalid = "let f %fn bool i32 @display\n    f true";
    assert_type_error(
        &program(defs, invalid),
        TypeDiagnosticCode::TraitBoundUnsatisfied,
    );
}

#[test]
fn the_parameter_type_of_a_higher_order_call_specializes_a_function_value() {
    let defs = r"fn apply %fn (fn i32 i32) i32 \f: f 7
fn id <.T> %fn .T .T \x: x";
    assert_eq!(run_main_i32(&program(defs, "apply @id")), 7);
    assert_eq!(run_main_i32(&program(defs, "apply id")), 7);
}

#[test]
fn a_nested_generic_value_can_depend_on_its_enclosing_type() {
    let src = program(
        r"fn outer <.T> %fn .T .T \x:
    fn first <.U> %fn .T fn .U .T \v\_: v
    let f %fn .T fn bool .T @first
    f x true",
        "if outer true outer 32 0",
    );
    assert_eq!(run_main_i32(&src), 32);
}

#[test]
fn two_identical_local_names_cannot_confuse_a_generic_parameter_with_a_fixed_type() {
    let src = program(
        r"fn outer <.T> %fn .T .T \x:
    fn id <.T> %fn .T .T \v: v
    let f %fn bool bool @id
    let g %fn .T .T @id
    if f true g x x",
        "outer 37",
    );
    assert_eq!(run_main_i32(&src), 37);
}

#[test]
fn a_function_annotation_rejects_incompatible_parameter_types_even_if_unused() {
    let src = program(
        r"fn inc %fn i32 i32 \x: x",
        "let f %fn bool i32 @inc\n    0",
    );
    assert_type_error(&src, TypeDiagnosticCode::AnnotationMismatch);
}

#[test]
fn an_indirect_call_checks_the_signature_instead_of_copying_argument_types() {
    let src = program(r"fn inc %fn i32 i32 \x: x", "let f @inc\n    f true");
    assert_type_error(&src, TypeDiagnosticCode::ArgumentMismatch);
    let wrong = program(r"fn call %fn (fn i32 i32) i32 \f: f 1.25", "0");
    assert_type_error(&wrong, TypeDiagnosticCode::ArgumentMismatch);
}

#[test]
fn a_function_value_used_in_a_let_gets_a_complete_annotation_before_its_first_call() {
    let src = program(
        r"fn id <.T> %fn .T .T \v: v",
        "let f %fn bool bool @id\n    3",
    );
    assert_eq!(run_main_i32(&src), 3);
}

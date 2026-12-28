use super::{assert_use_and_origins, compile_move_test, is_cell_diag, Cell, TOKEN};

fn program(condition: &str, body: &str) -> String {
    let declarations = TOKEN.replace(
        "#no_prelude",
        "#no_prelude\n#import \"core/math/bool\" as *",
    );
    format!(
        r#"{declarations}fn probe %fn Token bool \token:
    true

fn run %fn bool i32 \flag:
    let token Token 1
    while {condition}:
        do: {body}
    inspect &token

fn main %fn void i32 \void:
    run false
"#
    )
}

#[test]
fn moves_in_unreachable_loop_bodies() {
    for condition in ["false", "and false flag", "and flag false", "or false false"] {
        let source = program(condition, "consume token");
        compile_move_test(&source).unwrap();
    }
}

#[test]
fn moves_in_a_false_loop_condition() {
    let source = program("and false probe token", "unit");
    let errors = compile_move_test(&source).unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(is_cell_diag(&errors[0], Cell::Moved));
    let origin = source.find("probe token").unwrap() + "probe ".len();
    assert_use_and_origins(&source, &errors[0], "&token", &[origin]);
}

fn assert_possible_move(source: &str) {
    let errors = compile_move_test(source).unwrap_err();
    assert!(
        errors.iter().any(|d| is_cell_diag(d, Cell::PossiblyMoved)),
        "{errors:#?}"
    );
}

#[test]
fn potentially_repeated_moves() {
    for condition in ["flag", "and true flag", "or false flag"] {
        assert_possible_move(&program(condition, "consume token"));
    }
}

#[test]
fn an_unrelated_function_named_and() {
    let source = program("and false flag", "consume token").replace(
        r#"#import "core/math/bool" as *"#,
        r#"fn and %fn bool fn bool bool \left\right: right"#,
    );
    assert_possible_move(&source);
}

#[test]
fn the_counter_of_an_enclosing_loop() {
    let declarations = TOKEN.replace(
        "#no_prelude",
        "#no_prelude\n#import \"core/math/i32\" as *",
    );
    let source = format!(
        r#"{declarations}fn main %fn void i32 \void:
    let token Token 1
    let mut i 0
    while lt i 2:
        do:
            while eq i 1:
                do:
                    consume token
                    set i 2
            set i add i 1
    inspect &token
"#
    );
    assert_possible_move(&source);
}

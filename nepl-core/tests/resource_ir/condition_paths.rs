use super::*;

fn check_condition(condition: &str, other: &str) -> Vec<CellState> {
    let source = format!(
        r#"
#entry main
#indent 4
#target core
#import "core/math/bool" as *
#import "core/math/i32/compare" as *

struct Token:
    f %fn i32 i32

fn token_id %fn i32 i32 \x:
    x

fn consume %fn Token i32 \_:
    1

fn run %fn bool i32 \flag:
    let t %Token Token @token_id
    let u %Token Token @token_id
    let zero %i32 0
    if {condition}:
        then:
            consume t
        else:
            {other}
    consume t

fn main %fn void i32 \void:
    run false
"#
    );
    let (module, types) = typecheck_resource_source(&source);
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    report
        .diagnostics
        .into_iter()
        .map(|diagnostic| match diagnostic {
            ResourceCheckDiagnostic::CellUnavailable { state, .. } => state,
            other => panic!("unexpected diagnostic: {other:?}"),
        })
        .collect()
}

#[test]
fn move_on_only_one_dynamic_path_is_conditional() {
    assert_eq!(check_condition("flag", "0"), [CellState::MaybeMoved]);
}

#[test]
fn move_on_both_dynamic_paths_is_definite() {
    assert_eq!(check_condition("flag", "consume t"), [CellState::Moved]);
}

#[test]
fn independent_reads_keep_separate_diagnostics() {
    let other = "consume u\n            consume u\n            consume t";
    assert_eq!(
        check_condition("flag", other),
        [CellState::Moved, CellState::Moved]
    );
}

#[test]
fn a_move_in_an_unreachable_branch_does_not_consume_the_value() {
    assert!(check_condition("false", "0").is_empty());
    assert_eq!(check_condition("true", "0"), [CellState::Moved]);
}

#[test]
fn unknown_operands_cannot_be_omitted_from_boolean_conditions() {
    for condition in ["or flag ne zero 0", "and eq zero 0 flag"] {
        assert_eq!(
            check_condition(condition, "0"),
            [CellState::MaybeMoved],
            "{condition}"
        );
    }
}

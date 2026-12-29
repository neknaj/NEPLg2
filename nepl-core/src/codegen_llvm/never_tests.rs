use super::{emit_ll_from_module, tests::parse_module};
use alloc::{format, string::String};

fn lower(functions: &str) -> String {
    let source = format!(
        "#target llvm\n#entry main\n#no_prelude\nfn stop %fn i32 never \\_:\n    #intrinsic \"unreachable\"\n{functions}\n"
    );
    let ir = emit_ll_from_module(&parse_module(&source)).unwrap();
    let mut after_end = false;
    for line in ir.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if after_end {
            assert!(line.ends_with(':') || line == "}", "{ir}");
        }
        after_end = line == "unreachable";
    }
    ir
}

#[test]
fn only_a_returning_branch_reaches_a_value_join() {
    for choice in [
        "if flag 42 stop 1",
        "if flag stop 1 42",
        "match flag:\n        true: 42\n        _: %i32 stop 1",
        "match flag:\n        true: %i32 stop 1\n        _: 42",
    ] {
        let ir = lower(&format!(
            "fn pick %fn bool i32 \\flag:\n    {choice}\nfn main %fn void i32 \\void:\n    pick true"
        ));
        let joins = ir.lines().filter(|l| {
            l.contains("br label %if_end") || l.contains("br label %match_end")
        });
        assert_eq!(joins.count(), 1, "{ir}");
        assert!(ir.contains("store i32 42"), "{ir}");
        assert!(ir.lines().any(|l| l.contains("call void") && l.contains("stop")), "{ir}");
        assert!(ir.matches("  unreachable").count() >= 2, "{ir}");
    }
}

#[test]
fn all_divergent_arms_have_no_join_or_synthetic_return() {
    let ir = lower(r#"fn main %fn void i32 \void:
    match true:
        true: stop 1
        _: stop 2"#);
    assert!(!ir.contains("match_end"), "{ir}");
    assert!(!ir.contains("ret i32 0"), "{ir}");
    assert!(!ir.contains("ret void"), "{ir}");
}

#[test]
fn a_diverging_condition_or_argument_ends_the_current_path() {
    for body in [
        "if stop 1 22 33",
        "take visit 6 stop 2 visit 7",
        "stop 3;\n    visit 7",
    ] {
        let ir = lower(&format!(
            "fn take %fn i32 fn i32 fn i32 i32 \\x\\_\\_: x\nfn visit %fn i32 i32 \\x: x\nfn main %fn void i32 \\void:\n    {body}"
        ));
        assert!(ir.lines().any(|l| l.contains("call void") && l.contains("stop")), "{ir}");
        assert!(!ir.contains("if_then"), "{ir}");
        assert!(!ir.lines().any(|l| l.contains("call i32") && l.contains("take")), "{ir}");
        let mut visits = ir.lines().filter(|l| l.contains("call i32") && l.contains("visit"));
        if body.starts_with("take") {
            assert!(visits.next().is_some_and(|l| l.ends_with("(i32 6)")), "{ir}");
        }
        assert!(visits.next().is_none(), "{ir}");
    }
}

#[test]
fn known_and_indirect_calls_distinguish_never_from_unit() {
    let source = r#"fn touch %fn i32 unit \_: unit
fn invoke %fn fn i32 never fn i32 never \f\x:
    f x
fn main %fn void i32 \void:
    touch 9
    invoke @stop 4"#;
    let dynamic = source.replace(
        "invoke @stop 4",
        "let mut halt %fn i32 never @stop\n    invoke halt 4",
    );
    for (program, indirect) in [(source, false), (dynamic.as_str(), true)] {
        let ir = lower(program);
        assert_eq!(ir.contains("calli_case"), indirect, "{ir}");
        assert!(!ir.contains("calli_end"), "{ir}");
        assert_eq!(ir.lines().filter(|l| l.contains("call void") && l.contains("touch")).count(), 1, "{ir}");
        assert!(ir.lines().any(|l| l.contains("call void") && l.contains("stop")), "{ir}");
        assert!(ir.lines().filter(|l| l.trim() == "unreachable").count() >= 3, "{ir}");
    }
}

#[test]
fn never_entry_does_not_synthesize_a_success_exit_status() {
    for entry in ["main", "boot"] {
        let source = format!(
            "#target llvm\n#entry {entry}\n#no_prelude\nfn {entry} %fn void never \\void:\n    #intrinsic \"unreachable\"\n"
        );
        let ir = emit_ll_from_module(&parse_module(&source)).unwrap();
        assert!(ir.contains("define i32 @main()"), "{ir}");
        assert!(!ir.contains("ret i32 0"), "{ir}");
        assert!(!ir.contains("ret void"), "{ir}");
    }
}

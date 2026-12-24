use super::*;

const SOURCE: &str = r#"#entry main
#indent 4
#target wasm
#import "core/result" as *
#import "core/mem" as *

enum Socket:
    First %RegionToken u8
    Second %RegionToken u8

fn attach %fn RegionToken u8 fn bool Socket \data\first:
    if first Socket::First data Socket::Second data

fn make %fn bool Result Socket i32 \first:
    match alloc_region<u8> 16:
        Result::Ok data:
            Result::Ok attach data first
        Result::Err _:
            Result::Err 1

fn release %fn Result Socket i32 i32 \r:
    match unwrap_ok r:
        Socket::First data:
            let _ dealloc_region data
            1
        Socket::Second data:
            let _ dealloc_region data
            2

fn main %fn void i32 \void:
"#;

fn assert_owner_diagnostic(body: &str, location: &str, code: &str) {
    let source = format!("{SOURCE}{body}\n");
    let error = compile_resource_source_with_target(&source, CompileTarget::Wasm)
        .expect_err("the allocation can reach this exit without being released");
    let nepl_core::CoreError::Diagnostics(diagnostics) = error else {
        panic!("expected owner diagnostics");
    };
    let errors: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let d = errors[0];
    assert_eq!(d.code.as_str(), code, "{d:#?}");
    let start = source.rfind(location).unwrap();
    assert_eq!(d.primary.span.start as usize, start, "{d:#?}");
    assert!(!d.helps.is_empty());
    if location == "_" {
        assert!(d.message.contains("`_`"), "{d:#?}");
    }
}

#[test]
fn unhandled_result_points_to_the_binding_or_statement_once() {
    for (body, location) in [
        ("    make true;\n    0", "make true"),
        ("    if true make true make false;\n    0", "if true"),
        ("    match make true:\n        Result::Ok data:\n            Result::Ok data\n        Result::Err e:\n            Result::Err e\n    0", "match make"),
        ("    let ignored make false\n    0", "let ignored"),
        ("    let _ make true\n    0", "_"),
    ] {
        assert_owner_diagnostic(body, location, "resource.owner.leak");
    }
}

#[test]
fn ignored_payload_points_to_the_pattern() {
    assert_owner_diagnostic(
        "    match make true:\n        Result::Err _:\n            1\n        Result::Ok _:\n            0",
        "_",
        "resource.owner.maybe_leak",
    );
}

#[test]
fn overwriting_a_pending_result_reports_only_the_old_value() {
    let body = "    let mut r make true\n    set r make false\n    release r";
    assert_owner_diagnostic(body, "set r", "resource.owner.leak");
}

#[test]
fn moving_or_reinitializing_a_handled_result_is_valid() {
    for body in [
        "    let result make false\n    let r result\n    release r",
        "    let r if true make true make false\n    release r",
        "    let mut r make true\n    release r;\n    set r make false\n    release r",
    ] {
        compile_resource_source_with_target(&format!("{SOURCE}{body}"), CompileTarget::Wasm)
            .expect("both variants release their storage exactly once");
    }
}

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

fn switch %fn Socket Socket \socket:
    let data match socket:
        Socket::First data:
            data
        Socket::Second data:
            data
    attach data false

fn relay %fn Socket Socket \socket:
    socket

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
    assert_owner_diagnostic(body, "r make false", "resource.owner.leak");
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

const UPDATES: &[&str] = &[
    r#"    let mut repeat true
    while repeat:
        do:
            set socket switch socket
            set repeat false"#,
    r#"    if:
        true
        then:
            set socket switch socket
        else:
            unit"#,
    r#"    match make true:
        Result::Ok other:
            let _ release Result::Ok other
            set socket switch socket
        Result::Err _:
            unit"#,
];

fn update_socket(body: &str, finish: &str) -> String {
    format!("{SOURCE}    let mut socket unwrap_ok make true\n{body}\n    {finish}\n")
}

#[test]
fn variant_updates_preserve_ownership_across_control_flow() {
    for body in UPDATES {
        let src = update_socket(body, "release Result::Ok socket");
        compile_resource_source_with_target(&src, CompileTarget::Wasm)
            .unwrap_or_else(|err| panic!("{body}\n{err:?}"));
    }
}

#[test]
fn an_unreleased_updated_owner_is_still_reported() {
    for body in UPDATES {
        let src = update_socket(body, "0");
        let error = compile_resource_source_with_target(&src, CompileTarget::Wasm)
            .expect_err("the socket still owns the region after the join");
        let nepl_core::CoreError::Diagnostics(diagnostics) = error else {
            panic!("expected owner diagnostics");
        };
        let errors: Vec<_> = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "{body}\n{errors:?}");
        let diagnostic = errors[0];
        assert_eq!(
            diagnostic.code.as_str(),
            "resource.owner.leak",
            "{body}\n{diagnostic:?}"
        );
        assert_eq!(
            diagnostic.primary.span.start as usize,
            src.find("let mut socket").unwrap()
        );
    }
}

#[test]
fn forwarding_the_same_owner_does_not_duplicate_it() {
    for body in [
        "    set socket relay socket",
        "    set socket socket |> relay |> relay",
        "    let pass %fn Socket Socket @relay\n    set socket socket |> pass",
        &UPDATES[0].replace("switch socket", "socket |> relay"),
    ] {
        let src = update_socket(body, "release Result::Ok socket");
        compile_resource_source_with_target(&src, CompileTarget::Wasm)
            .unwrap_or_else(|err| panic!("{body}\n{err:?}"));
    }
}

#[test]
fn scalar_alternatives_do_not_allocate_storage() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/option" as *
#import "core/math" as *
#import "core/traits/copy" as *

fn lookup %fn str fn bool Option i32 \name\found:
    if found then some 65 else none

fn choose %fn bool fn bool fn i32 fn i32 fn i32 fn i32 i32 \outer\inner\a\b\c\d:
    if outer:
        then:
            if inner then a else b
        else:
            if inner then c else d

fn main %fn void i32 \void:
    let n lookup "A" true |> unwrap_or -1
    let m choose true false 0 65 2 3
    if eq n m then 1 else 0
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("selecting scalar inputs must not create a release obligation");
}

#[test]
fn a_fresh_allocation_in_one_branch_still_requires_release() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/traits/copy" as *
#import "core/mem/allocator" as *

fn select %fn bool fn bool fn i32 fn i32 i32 \fresh\first\a\b:
    if fresh:
        then:
            alloc_raw 16
        else:
            if first then a else b

fn main %fn void i32 \void:
    let p select true false 64 128
    0
"#;
    for (body, leaked) in [("    0", true), ("    dealloc_raw p 16\n    0", false)] {
        let source = source.replace("    0\n", &format!("{body}\n"));
        let (module, types) = monomorphize_resource_source(&source);
        let resource = lower_hir_module(&module, &types);
        let report = check_resource_owner_obligations(&resource, &types);
        assert_eq!(report.diagnostics.iter().any(|d| matches!(d,
            ResourceOwnerDiagnostic::OwnerLeaked { function, .. } if function.starts_with("main__")
        )), leaked, "{:?}", report.diagnostics);
        if !leaked {
            assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
        }
    }
}

fn selected_address_diagnostics(body: &str) -> Vec<ResourceOwnerDiagnostic> {
    let source = format!(
        r#"#entry main
#target core
#no_prelude
#import "core/traits/copy" as *
#import "core/mem/allocator" as *
#import "core/option" as *

fn choose %fn bool fn i32 fn i32 i32 \first\a\b:
    if first then a else b

fn main %fn void i32 \void:
    let p alloc_raw 16
{body}
    0
"#
    );
    let (module, types) = monomorphize_resource_source(&source);
    let resource = lower_hir_module(&module, &types);
    check_resource_owner_obligations(&resource, &types).diagnostics
}

#[test]
fn selected_addresses_retain_their_release_obligation() {
    for call in [
        "choose true p 0",
        "choose false 0 p",
        "unwrap_or Option::Some p 0",
        "some p |> unwrap_or 0",
        "unwrap_or none p",
    ] {
        let binding = format!("    let q {call}");
        let leaked = selected_address_diagnostics(&binding);
        assert!(
            matches!(leaked.as_slice(),
                [ResourceOwnerDiagnostic::OwnerLeaked { function, .. }] if function.starts_with("main__")
            ),
            "{call} {leaked:?}"
        );
        let released = selected_address_diagnostics(&format!("{binding}\n    dealloc_raw q 16"));
        assert!(released.is_empty(), "{call} {released:?}");
    }
}

#[test]
fn releasing_the_selected_address_does_not_release_the_other_input() {
    for call in ["choose false p other", "unwrap_or some other p"] {
        let body = format!("    let other alloc_raw 16\n    let q {call}\n    dealloc_raw q 16");
        let leaked = selected_address_diagnostics(&body);
        assert!(
            matches!(leaked.as_slice(),
                [ResourceOwnerDiagnostic::OwnerLeaked { place, .. }] if place.root == PlaceRoot::Local("p".into())
            ),
            "{call} {leaked:?}"
        );
        let released = selected_address_diagnostics(&format!("{body}\n    dealloc_raw p 16"));
        assert!(released.is_empty(), "{call} {released:?}");
    }
    let invalid =
        selected_address_diagnostics("    let q unwrap_or some 1 p\n    dealloc_raw q 16");
    assert!(invalid.iter().any(|d| matches!(
        d,
        ResourceOwnerDiagnostic::OwnerUnavailable {
            operation: ResourceOwnerOperation::Dealloc,
            ..
        }
    )));
    assert!(invalid.iter().any(
        |d| matches!(d, ResourceOwnerDiagnostic::OwnerLeaked { place, .. }
        if place.root == PlaceRoot::Local("p".into()))
    ));
}

// ビルダーをそのまま返す経路と、追記の結果を返す経路が合流する。
// 追記に失敗した場合、呼び出し先が入力を解放する。
const FORWARD_RESULT: &str = r#"#entry main
#target core
#import "alloc/string/builder" as *
#import "core/field" as *
#import "core/result" as *

struct PendingText:
    out %StringBuilder

fn forward %fn StringBuilder Result StringBuilder str \out:
    sb_append_result out ","

fn separate %fn StringBuilder fn bool Result StringBuilder str \out\first:
    if first Result::Ok out forward out

fn update %fn PendingText fn bool Result PendingText str \pending\first:
    match separate get pending "out" first:
        Result::Err e:
            Result::Err e
        Result::Ok next:
            Result::Ok PendingText next

fn main %fn bool i32 \first:
    let pending PendingText unwrap_ok string_builder_new_result
    match update pending first:
        Result::Err _:
            1
        Result::Ok updated:
            string_builder_free get updated "out"
            0
"#;

#[test]
fn forwarding_a_call_and_returning_an_owner_have_distinct_exit_obligations() {
    let branch = "    if first Result::Ok out forward out";
    for path in [
        branch,
        "    if first forward out Result::Ok out",
        "    match first:\n        true:\n            let result forward out\n            result\n        _:\n            Result::Ok out",
    ] {
        compile_resource_source_with_target(
            &FORWARD_RESULT.replace(branch, path),
            CompileTarget::Wasm,
        )
        .expect("the caller releases the owner on success and the callee on error");
    }
}

#[test]
fn forwarding_a_call_still_requires_releasing_only_the_returned_owner() {
    let release = "            string_builder_free get updated \"out\"\n";
    assert_compile_resource_source_reports_code(
        &FORWARD_RESULT.replace(release, ""),
        CompileTarget::Wasm,
        "resource.owner.maybe_leak",
    );
    assert_compile_resource_source_reports_code(
        &FORWARD_RESULT.replace(
            release,
            &format!("{release}            string_builder_free get pending \"out\"\n"),
        ),
        CompileTarget::Wasm,
        "resource.cell.moved",
    );
}

const LOCAL_ALLOCATION: &str = r#"#entry main
#target core
#import "alloc/string/builder" as *
#import "core/field" as *
#import "core/result" as *

struct PendingText:
    out %StringBuilder

fn wrap %fn Result StringBuilder str Result PendingText str \r:
    match r:
        Result::Ok b:
            Result::Ok PendingText b
        Result::Err e:
            Result::Err e

fn create %fn void Result PendingText str \void:
    string_builder_new_result |> wrap

fn main %fn void i32 \void:
    let text create |> unwrap_ok
"#;

#[test]
fn a_local_allocation_returned_through_a_result_adapter_stays_owned() {
    assert_compile_resource_source_reports_code(
        &format!("{LOCAL_ALLOCATION}    0\n"),
        CompileTarget::Wasm,
        "resource.owner.leak",
    );
    compile_resource_source_with_target(
        &format!("{LOCAL_ALLOCATION}    string_builder_free get text \"out\"\n    0\n"),
        CompileTarget::Wasm,
    )
    .expect("the adapter transfers its successful allocation to the caller");
}

const FORWARD_COPY_VIEW: &str = r#"#entry main
#target core
#import "alloc/io" as *
#import "core/result" as *
#import "core/traits/copy" as *

enum Source:
    Text %str
    Bytes %ByteBuf

fn decode %fn Source Result str str \source:
    match source:
        Source::Text text:
            Result::Ok text
        Source::Bytes bytes:
            free bytes
            Result::Err "binary"

fn forward %fn Source Result str str \source:
    decode source

fn main %fn void i32 \void:
    match forward Source::Text "input":
        Result::Ok _:
            1
        Result::Err _:
            0
"#;

#[test]
fn forwarding_a_mixed_enum_does_not_create_an_owner_for_a_copy_view() {
    for arg in [r#"Source::Text "input""#, "Source::Bytes empty"] {
        let source = FORWARD_COPY_VIEW.replace(r#"Source::Text "input""#, arg);
        for call in ["decode", "forward"] {
            compile_resource_source_with_target(
                &source.replace("match forward", &format!("match {call}")),
                CompileTarget::Wasm,
            )
            .expect("forwarding a Copy view must not create an allocation");
        }
    }
}

#[test]
fn a_mixed_enum_still_requires_releasing_its_owner_payload() {
    assert_compile_resource_source_reports_code(
        &FORWARD_COPY_VIEW.replace("            free bytes\n", ""),
        CompileTarget::Wasm,
        "resource.owner.maybe_leak",
    );
}

const NESTED_EVENT: &str = r#"#entry main
#target core
#no_prelude
#import "alloc/io/bytebuf" as *
#import "core/result" as *

enum Event:
    Data %ByteBuf
    Closed

fn receive %fn ByteBuf fn bool Result Event i32 \data\closed:
    if closed:
        then:
            free data
            Result::Ok Event::Closed
        else: Result::Ok Event::Data data

fn extract %fn Result Event i32 Event \input:
    match input:
        Result::Ok value: value
        Result::Err _:
            #intrinsic "unreachable"

fn main %fn void i32 \void:
    let data unwrap_ok from_str "abc"
    match unwrap_ok receive data false:
        Event::Closed: unit
        Event::Data bytes: free bytes
    0
"#;

#[test]
fn selecting_an_empty_inner_variant_excludes_the_sibling_owner() {
    for call in ["unwrap_ok", "extract"] {
        let source = NESTED_EVENT.replace("unwrap_ok receive", &format!("{call} receive"));
        let closed = source
            .replace("receive data false", "receive data true")
            .replace("Event::Data bytes: free bytes", "_:\n            #intrinsic \"unreachable\"");
        let moved = source.replace(
            &format!("match {call} receive data false:"),
            &format!("let event {call} receive data false\n    match event:"),
        );
        for input in [&source, &closed, &moved] {
            compile_resource_source_with_target(input, CompileTarget::Wasm)
                .unwrap_or_else(|err| panic!("{input}\n{err:?}"));
        }
        assert_compile_resource_source_reports_code(
            &source.replace("Event::Data bytes: free bytes", "Event::Data _: unit"),
            CompileTarget::Wasm,
            "resource.owner.maybe_leak",
        );
        assert_compile_resource_source_reports_code(
            &source.replace(
                "Data bytes: free bytes",
                "Data bytes:\n            free bytes\n            free bytes",
            ),
            CompileTarget::Wasm,
            "resource.cell.moved",
        );
    }
}

const FRESH_EVENT: &str = r#"#entry main
#target core
#no_prelude
#import "alloc/io/bytebuf" as *
#import "core/result" as *

enum Event:
    Data %ByteBuf
    Closed

fn receive %fn bool Event \closed:
    if closed:
        then: Event::Closed
        else: Event::Data unwrap_ok from_str "abc"

fn main %fn void i32 \void:
    match receive false:
        Event::Closed: unit
        _: unit
    0
"#;

#[test]
fn unbound_payloads_keep_the_owner_obligation_for_every_remaining_variant() {
    for input in [
        FRESH_EVENT.to_string(),
        FRESH_EVENT.replace("        _: unit", "        Event::Data: unit"),
        FRESH_EVENT.replace("        _: unit", "        Event::Data _: unit"),
        FRESH_EVENT.replace("        _: unit", "        Event::Data bytes: unit"),
        FRESH_EVENT.replace("        Event::Closed: unit\n", ""),
        FRESH_EVENT.replace("    Closed\n", "    Closed\n    Paused\n"),
        FRESH_EVENT.replace(
            "match receive false:",
            "let event receive false\n    match event:",
        ),
        FRESH_EVENT
            .replace("enum Event:", "enum Event<.T>:")
            .replace("Data %ByteBuf", "Data %.T")
            .replace("bool Event ", "bool Event ByteBuf "),
    ] {
        assert_compile_resource_source_reports_code(
            &input,
            CompileTarget::Wasm,
            "resource.owner.maybe_leak",
        );
    }
}

#[test]
fn a_returned_owner_survives_a_control_expression_before_the_local_binding() {
    for selector in [
        "if active:\n        then: receive false\n        else: Event::Closed",
        "match active:\n        true: receive false\n        false: Event::Closed",
    ] {
        let program = FRESH_EVENT
            .replace(
                "fn main %fn void i32 \\void:\n    match receive false:",
                &format!("fn inspect %fn bool i32 \\active:\n    let event {selector}\n    match event:"),
            )
            .replace("        _: unit", "        Event::Data bytes: free bytes");
        let source = format!("{program}\nfn main %fn void i32 \\void:\n    inspect true\n");
        compile_resource_source_with_target(&source, CompileTarget::Wasm)
            .unwrap_or_else(|err| panic!("{source}\n{err:?}"));
        for discarded in ["Event::Data _: unit", "_: unit"] {
            let leaked = source.replace("Event::Data bytes: free bytes", discarded);
            assert_compile_resource_source_reports_code(
                &leaked,
                CompileTarget::Wasm,
                "resource.owner.maybe_leak",
            );
        }
    }
}

#[test]
fn a_wildcard_does_not_discard_a_borrow_or_a_payload_handled_elsewhere() {
    let released = FRESH_EVENT.replace("Event::Closed: unit", "Event::Data bytes: free bytes");
    let borrowed = released.replace(
        "match receive false:",
        "let event receive false\n    match &event:\n        Event::Closed: unit\n        _: unit\n    match event:",
    );
    let diverging = FRESH_EVENT
        .replace("receive false", "receive true")
        .replace("        _: unit", "        _:\n            #intrinsic \"unreachable\"");
    for input in [&released, &borrowed, &diverging] {
        compile_resource_source_with_target(input, CompileTarget::Wasm)
            .unwrap_or_else(|err| panic!("{input}\n{err:?}"));
    }
}

#[test]
fn a_wildcard_in_a_returned_match_preserves_pending_result_owners() {
    let source = r#"#entry main
#target core
#no_prelude
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn receive %fn bool Result ByteBuf i32 \closed:
    if closed:
        then: Result::Err 2
        else: Result::Ok unwrap_ok from_str "abc"

fn check %fn void Result i32 i32 \void:
    match receive false:
        Result::Err _: Result::Err 7
        _: Result::Ok 1

fn main %fn void i32 \void:
    unwrap_ok check
"#;
    let explicit = source.replace("_: Result::Ok 1", "Result::Ok: Result::Ok 1");
    for input in [source, explicit.as_str()] {
        assert_compile_resource_source_reports_code(input, CompileTarget::Wasm, "resource.owner.leak");
    }
    let released = source.replace(
        "_: Result::Ok 1",
        "Result::Ok bytes:\n            free bytes\n            Result::Ok 1",
    );
    compile_resource_source_with_target(&released, CompileTarget::Wasm).unwrap();
}

const PENDING_RESULT: &str = include_str!("../../../tests/compiler/pending_owner_returns.n.md");

#[test]
fn a_delegated_result_keeps_the_obligations_of_the_enclosing_match() {
    let text = PENDING_RESULT.replace("\r\n", "\n");
    let source = text
        .split_once("```neplg2\n")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0;
    compile_resource_source_with_target(source, CompileTarget::Wasm).unwrap();
    for release in ["            free e\n", "            free q\n"] {
        assert_compile_resource_source_reports_code(
            &source.replace(release, ""),
            CompileTarget::Wasm,
            "resource.owner.maybe_leak",
        );
        assert_compile_resource_source_reports_code(
            &source.replace(release, &release.repeat(2)),
            CompileTarget::Wasm,
            "resource.cell.moved",
        );
    }
    let dropped_error = source.replace(
        "        Result::Err e:\n            Result::Err e\n\nfn check",
        "        Result::Err e:\n            Result::Ok unit\n\nfn check",
    );
    assert_ne!(dropped_error, source);
    assert_compile_resource_source_reports_code(
        &dropped_error,
        CompileTarget::Wasm,
        "resource.owner.maybe_leak",
    );
}

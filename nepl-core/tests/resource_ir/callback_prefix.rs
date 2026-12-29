use super::{compile_resource_source_with_target, CompileTarget, FileId, Severity};

const BYTES: &str = r#"#entry main
#target core
#no_prelude
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn missing %fn void ByteBuf \void:
    match io_bytebuf_alloc_region 1:
        Result::Err _: empty
        Result::Ok region: io_bytebuf_finish_region region 1

fn decode %fn ByteBuf i32 \bytes:
    match from_utf8 bytes:
        Result::Err _: 1
        Result::Ok _: 0

fn written %fn void ByteBuf \void:
    match from_str "a":
        Result::Err _: empty
        Result::Ok bytes: bytes
"#;

fn check_reads(source: &str, expected: &[usize]) {
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        let diagnostics = match compile_resource_source_with_target(source, target) {
            Ok(()) => Vec::new(),
            Err(nepl_core::CoreError::Diagnostics(diagnostics)) => diagnostics,
            Err(other) => panic!("{target:?}: {other:?}"),
        };
        let mut actual = Vec::new();
        for diagnostic in &diagnostics {
            if diagnostic.severity == Severity::Error {
                let span = diagnostic.primary.span;
                assert_eq!(diagnostic.code.as_str(), "resource.cell.uninit", "{diagnostic:#?}");
                assert_eq!(span.file_id, FileId(0), "{diagnostic:#?}");
                actual.push(span.start as usize);
            }
        }
        actual.sort_unstable();
        assert_eq!(actual, expected, "{target:?} {source}\n{diagnostics:#?}");
    }
}

// 同じ仮引数に異なる関数値を渡す。読み取りの成否を、各呼び出しの位置で区別する。
fn check_calls(main: &str, calls: &[(&str, bool)]) {
    let mut source = String::from(BYTES);
    source.push_str(main);
    let mut expected = Vec::new();
    for &(call, uninitialized) in calls {
        source.push_str("    let _ ");
        if uninitialized {
            expected.push(source.len());
        }
        source.push_str(call);
        source.push('\n');
    }
    source.push_str("    0\n");
    check_reads(&source, &expected);
}

#[test]
fn each_callback_requires_only_the_bytes_it_reads() {
    check_calls(
        r#"
fn discard %fn ByteBuf i32 \bytes:
    free bytes
    0

fn invoke %fn fn ByteBuf i32 fn ByteBuf i32 \consume\bytes:
    consume bytes

fn main %fn void i32 \void:
    let f @decode
    let alias f
"#,
        &[
            ("invoke @discard missing", false),
            ("invoke f written", false),
            ("invoke f missing", true),
            ("invoke @discard missing", false),
            ("invoke alias missing", true),
            ("invoke @decode missing", true),
            ("f missing", true),
            ("decode missing", true),
            ("invoke f written", false),
        ],
    );
}

#[test]
fn the_returned_prefix_follows_each_callback_and_each_input() {
    check_calls(
        r#"
fn id %fn ByteBuf ByteBuf \bytes: bytes

fn reset %fn ByteBuf ByteBuf \bytes:
    free bytes
    empty

fn replace %fn ByteBuf ByteBuf \bytes:
    free bytes
    missing

fn apply %fn fn ByteBuf ByteBuf fn ByteBuf ByteBuf \action\bytes:
    action bytes

fn main %fn void i32 \void:
    let f @id
    let alias f
"#,
        &[
            ("decode f empty", false),
            ("decode apply f written", false),
            ("decode apply @reset missing", false),
            ("decode apply f missing", true),
            ("decode apply alias written", false),
            ("decode apply alias missing", true),
            ("decode apply @replace written", true),
            ("decode apply @reset missing", false),
            ("decode apply @id missing", true),
            ("decode apply f written", false),
        ],
    );
}

#[test]
fn and_then_checks_only_the_payload_created_by_an_invoked_callback() {
    let source = r#"#entry main
#target core
#no_prelude
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn unwritten %fn ByteBuf Result ByteBuf i32 \bytes:
    free bytes
    match io_bytebuf_alloc_region 1:
        Result::Err _: err 1
        Result::Ok region: ok io_bytebuf_finish_region region 1

fn main %fn void i32 \void:
    let operation @unwritten
    let incoming and_then err 42 operation
    let _ match incoming:
        Result::Err reason: reason
        Result::Ok skipped:
            match from_utf8 skipped:
                Result::Err _: 2
                Result::Ok _: 0
    let outgoing and_then ok empty operation
    match outgoing:
        Result::Err reason: reason
        Result::Ok produced:
            match from_utf8 produced:
                Result::Err _: 2
                Result::Ok _: 0
"#;
    check_reads(source, &[source.find("from_utf8 produced").unwrap()]);
}

#[test]
fn and_then_preserves_the_byte_written_before_finishing_a_builder() {
    let source = r#"#entry main
#target core
#no_prelude
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let built push byte_builder_empty 65 |> and_then @finish
    match built:
        Result::Err e:
            free e
            1
        Result::Ok bytes:
            match from_utf8 bytes:
                Result::Err _: 2
                Result::Ok _: 0
"#;
    check_reads(source, &[]);
}

const INVOKE: &str = r#"
fn discard %fn ByteBuf i32 \bytes:
    free bytes
    0

fn invoke %fn fn ByteBuf i32 fn ByteBuf i32 \consume\bytes:
    consume bytes
"#;

#[test]
fn branch_candidates_require_all_possible_reads_at_the_call_site() {
    let source = format!(r#"{BYTES}{INVOKE}
fn select %fn bool i32 \flag:
    let f %fn ByteBuf i32 if flag:
        then: @decode
        else: @discard
    let _ invoke f written
    invoke f missing

fn main %fn void i32 \void:
    select true
"#);
    check_reads(&source, &[source.find("invoke f missing").unwrap()]);
    let discard_only = source.replace("then: @decode", "then: @discard");
    check_reads(&discard_only, &[]);
}

#[test]
fn callback_reassignment_replaces_the_previous_input_requirements() {
    let source = format!(r#"{BYTES}{INVOKE}
fn main %fn void i32 \void:
    let mut f @discard
    let _ invoke f missing
    set f @decode
    let _ invoke f written
    let _ invoke f missing
    set f @discard
    invoke f missing
"#);
    let read = source.match_indices("invoke f missing").nth(1).unwrap().0;
    check_reads(&source, &[read]);
}

#[test]
fn a_forwarded_callback_reads_the_argument_passed_to_it() {
    let source = format!(r#"{BYTES}{INVOKE}
fn relay %fn ByteBuf fn fn ByteBuf i32 fn ByteBuf i32 \first\g\second:
    free first
    invoke g second

fn select %fn bool i32 \flag:
    let f %fn ByteBuf i32 if flag:
        then: @discard
        else: @decode
    let _ relay missing f written
    relay written f missing

fn main %fn void i32 \void:
    select false
"#);
    check_reads(&source, &[source.find("relay written f missing").unwrap()]);
}

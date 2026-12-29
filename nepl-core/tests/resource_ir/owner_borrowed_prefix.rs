//! 所有領域の上限を値渡しと排他借用の前後で照合する。

use super::{compile_resource_source_with_raw_boundary, CompileTarget};

fn assert_rejected(source: &str, read: &str) {
    let failure = compile_resource_source_with_raw_boundary(source, CompileTarget::Wasm)
        .expect_err("a read outside the initialized storage must be rejected");
    let nepl_core::CoreError::Diagnostics(diagnostics) = failure else {
        panic!("expected initialization diagnostics");
    };
    let offset = source.rfind(read).expect("missing read");
    assert!(diagnostics.iter().any(|d| d.code.as_str() == "resource.cell.uninit"
        && d.primary.span.start as usize == offset), "{diagnostics:#?}");
}

#[test]
fn a_projected_length_must_bound_the_exact_index_on_every_iteration() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/field" as field
#import "core/mem" as *
#import "core/math" as *
#import "core/option" as *

struct Packet:
    len %i32
    storage %RegionToken u8

fn prepare %fn &RegionToken u8 fn i32 Result unit str \storage\count:
    match fill region_ptr storage count 65:
        Result::Err e: Result::Err e
        Result::Ok _: Result::Ok unit

fn make %fn i32 Result Packet str \n:
    let storage %RegionToken u8 unwrap_ok alloc_region 4
    match prepare &storage n:
        Result::Ok _: Result::Ok Packet n storage
        Result::Err e:
            unwrap_ok dealloc_region storage
            Result::Err e

fn read_at %fn &RegionToken u8 fn i32 fn i32 i32 \storage\offset\limit:
    if or lt offset 0 ge offset limit:
        then 0
        else:
            match %Result MemPtr u8 str region_ptr_at storage offset:
                Result::Err _: 0
                Result::Ok ptr:
                    match load ptr:
                        Option::None: 0
                        Option::Some byte: byte

fn read_one %fn &Packet fn i32 i32 \packet\offset:
    let storage %&RegionToken u8 field::get_ref packet "storage"
    let limit %i32 *field::get_ref packet "len"
    read_at storage offset limit

fn scan %fn &Packet i32 \packet:
    let mut i 0
    let mut total 0
    while lt i 4:
        do:
            set total add total read_one packet i
            set i add i 1
    total

fn take %fn Packet i32 \packet:
    let total scan &packet
    unwrap_ok dealloc_region field::get packet "storage"
    total

fn relay %fn Result Packet str i32 \result:
    match result:
        Result::Err _: 0
        Result::Ok packet: take packet

fn main %impure fn void i32 \void:
    match make 3:
        Result::Err _: 0
        Result::Ok packet:
            relay Result::Ok packet
"#;
    compile_resource_source_with_raw_boundary(source, CompileTarget::Wasm)
        .expect("the loop reads only the three initialized bytes");
    for invalid in [
        source.replace("Packet n storage", "Packet 4 storage"),
        source.replace("0 ge offset limit", "0 gt offset limit"),
        source.replace("read_at storage offset limit", "read_at storage offset add limit 1"),
    ] {
        assert_ne!(invalid, source);
        assert_rejected(&invalid, "relay Result::Ok");
    }
}

const BORROW: &str = r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/field" as field
#import "core/mem" as *
#import "alloc/string/utf8" as utf

struct Packet:
    len %i32
    storage %RegionToken u8

fn scan %fn &Packet bool \owner:
    let length %i32 *field::get_ref owner "len"
    let data %&RegionToken u8 field::get_ref owner "storage"
    is_ok utf::string_utf8_validate_mem region_ptr data length

fn alter %impure fn &mut Packet unit \packet:
    field::put packet "len" 4

fn take %impure fn &mut Packet bool \packet:
    scan &*packet

fn main %impure fn void i32 \void:
    let raw %RegionToken u8 unwrap_ok alloc_region 4
    unwrap_ok fill region_ptr &raw 3 65
    let mut owner Packet 3 raw
    let ok take &mut owner
    unwrap_ok dealloc_region field::get owner "storage"
    if ok 1 0
"#;

#[test]
fn a_reborrow_checks_the_original_length_and_storage() {
    compile_resource_source_with_raw_boundary(BORROW, CompileTarget::Wasm)
        .expect("the exclusive borrow preserves both fields of the owner");
    for invalid in [
        BORROW.replace("Packet 3 raw", "Packet 4 raw"),
        BORROW.replace("    scan &*packet", r#"    field::put packet "len" 4
    scan &*packet"#),
        BORROW.replace("    scan &*packet", r#"    let other %RegionToken u8 unwrap_ok alloc_region 4
    field::put packet "storage" other
    scan &*packet"#),
    ] {
        assert_ne!(invalid, BORROW);
        assert_rejected(&invalid, "take &mut owner");
    }
}

#[test]
fn a_write_through_an_earlier_borrow_invalidates_the_old_length() {
    for update in [
        "alter &mut owner",
        "let _ take &mut owner\n    alter &mut owner",
        "let binding &mut owner\n    alter binding",
    ] {
        let invalid = BORROW.replace("let ok take", &format!("{update}\n    let ok take"));
        assert_rejected(&invalid, "take &mut owner");
    }
    let shared = BORROW.replace("let ok take &mut owner", "alter &mut owner\n    let ok scan &owner");
    assert_rejected(&shared, "scan &owner");
}

#[test]
fn every_reborrow_in_a_loop_requires_the_same_owner_and_bound() {
    let source = BORROW
        .replace("#import \"core/result\" as *", "#import \"core/result\" as *\n#import \"core/math\" as *")
        .replace("fn main ", r#"fn forward %impure fn &mut Packet bool \packet:
    let mut valid true
    let mut index 0
    while lt index 2:
        do:
            set valid take &mut *packet
            set index add index 1
    valid

fn main "#)
        .replace("let ok take", "let ok forward");
    compile_resource_source_with_raw_boundary(&source, CompileTarget::Wasm)
        .expect("the helper reborrows the same region on both iterations");
    for invalid in [
        source.replace("Packet 3 raw", "Packet 4 raw"),
        source.replace("    scan &*packet", r#"    field::put packet "len" 4
    scan &*packet"#),
        source.replace("    scan &*packet", r#"    let other %RegionToken u8 unwrap_ok alloc_region 4
    field::put packet "storage" other
    scan &*packet"#),
    ] {
        assert_ne!(invalid, source);
        assert_rejected(&invalid, "forward &mut owner");
    }
}

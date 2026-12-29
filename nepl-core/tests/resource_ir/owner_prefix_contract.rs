//! 所有者を引数に取る関数で、追記前の必要範囲と追記後の読み出し範囲を照合する。

use super::{
    assert_compile_resource_source_reports_code, compile_resource_source_with_target, CompileTarget,
};

const APPEND: &str = r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/str" as text
#import "alloc/io/bytebuilder" as b
#import "alloc/string/builder" as s
#import "alloc/string/builder" as { StringBuilder }

fn build %fn StringBuilder Result str StdErrorKind \builder:
    s::try_build unwrap_ok s::try_append builder "a"

fn main %impure fn void i32 \void:
    text::len unwrap_ok build s::string_builder_empty
"#;

#[test]
fn a_callee_can_read_the_byte_it_appended_to_an_empty_argument() {
    compile_resource_source_with_target(APPEND, CompileTarget::Wasm)
        .expect("the successful append initializes the first byte");
}

#[test]
fn matching_the_append_result_preserves_the_updated_argument_range() {
    let source = APPEND.replace(
        r#"s::try_build unwrap_ok s::try_append builder "a""#,
        r#"match s::try_append builder "a":
        Result::Err e: Result::Err e
        Result::Ok out: s::try_build out"#,
    );
    assert_ne!(source, APPEND);
    compile_resource_source_with_target(&source, CompileTarget::Wasm)
        .expect("only the successful branch reads the updated argument");
}

#[test]
fn an_append_requires_the_original_prefix_to_be_initialized_by_the_caller() {
    let source = APPEND.replace(
        "text::len unwrap_ok build s::string_builder_empty",
        r#"let initial unwrap_ok b::byte_builder_with_capacity 4
    let written unwrap_ok b::push initial "p"
    text::len unwrap_ok build s::string_builder_from_byte_builder written"#,
    );
    compile_resource_source_with_target(&source, CompileTarget::Wasm)
        .expect("the caller supplies one byte and the callee appends another");
    let gap = source.replace(
        "text::len unwrap_ok build s::string_builder_from_byte_builder written",
        r#"let oversized s::string_builder_from_byte_builder b::byte_builder_with_len written 2
    text::len unwrap_ok build oversized"#,
    );
    assert_ne!(source, gap);
    assert_compile_resource_source_reports_code(&gap, CompileTarget::Wasm, "resource.cell.uninit");
}

#[test]
fn an_append_does_not_initialize_bytes_after_the_new_length() {
    let gap = APPEND.replace(
        r#"s::try_build unwrap_ok s::try_append builder "a""#,
        r#"let out unwrap_ok s::try_append builder "a"
    let raw s::string_builder_into_byte_builder out
    s::try_build s::string_builder_from_byte_builder b::byte_builder_with_len raw 2"#,
    );
    assert_ne!(gap, APPEND);
    assert_compile_resource_source_reports_code(&gap, CompileTarget::Wasm, "resource.cell.uninit");
}

#[test]
fn a_path_slice_and_an_optional_suffix_preserve_their_own_lengths() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/str" as text
#import "alloc/string/builder" as s
#import "alloc/string/builder" as { StringBuilder }

fn build %fn StringBuilder fn str Result str StdErrorKind \builder\path:
    let joined s::try_append_slice builder path 0 text::len path
    let complete %Result StringBuilder StdErrorKind match joined:
        Result::Err e: Result::Err e
        Result::Ok out:
            if:
                text::ends_with path ".nepl"
                then: Result::Ok out
                else: s::try_append out ".nepl"
    match complete:
        Result::Err e: Result::Err e
        Result::Ok out: s::try_build out

fn main %impure fn void i32 \void:
    match s::string_builder_with_capacity_result 12:
        Result::Err _: 1
        Result::Ok builder:
            text::len unwrap_ok build builder "module"
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("both suffix branches consume exactly the initialized path");
}

#[test]
fn nested_appends_require_a_valid_prefix_after_each_inner_and_outer_update() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/str" as text
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "alloc/io/bytebuilder" as b
#import "alloc/string/builder" as s
#import "alloc/string/builder" as { StringBuilder }

fn outer %fn StringBuilder fn i32 StringBuilder \prefix\count:
    let mut out prefix
    let mut i 0
    while lt i count:
        do:
            set out s::sb_append out "|"
            let mut j 0
            while lt j i:
                do:
                    set out s::sb_append out "x"
                    set j add j 1
            set i add i 1
    out

fn main %impure fn void i32 \void:
    let initial unwrap_ok s::string_builder_with_capacity_result 8
    let prefix s::sb_append initial "s"
    let out outer prefix 3
    text::len s::sb_build out
"#;
    // 先頭の 1 バイトと各行の区切り 3 バイトに、内側で 0、1、2 バイトを追記する。
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("each row starts with the initialized prefix from the previous row");

    // どちらも最終長は 7 だが、最終行で 1 バイトだけ書かずに長さを増やす。
    let inner_gap = source.replace(
        r#"set out s::sb_append out "x""#,
        r#"set out if eq j 0:
                        then: s::sb_append out "x"
                        else:
                            let raw s::string_builder_into_byte_builder out
                            s::string_builder_from_byte_builder b::byte_builder_with_len raw 7"#,
    );
    let outer_gap = source.replace(
        r#"set out s::sb_append out "|""#,
        r#"set out if eq i 2:
                then:
                    let raw s::string_builder_into_byte_builder out
                    s::string_builder_from_byte_builder b::byte_builder_with_len raw 5
                else: s::sb_append out "|""#,
    );
    for gap in [inner_gap, outer_gap] {
        assert_ne!(source, gap);
        assert_compile_resource_source_reports_code(
            &gap,
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
}

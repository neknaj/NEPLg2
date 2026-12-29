//! 所有領域の初期化範囲を、追記、再確保、列挙値、反復を経て照合する。

use super::{
    assert_compile_resource_source_reports_code, compile_resource_source_with_target, CompileTarget,
};

fn borrowed_read(setup: &str, expression: &str) -> String {
    format!(r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as {{ ByteBuf }}

fn main %impure fn void i32 \void:
    {setup}
    let result {expression}
    buf::free bytes
    if result 1 0
"#)
}

#[test]
fn a_borrowed_read_may_use_a_length_verified_on_its_own_path() {
    let initialized = r#"let bytes unwrap_ok buf::from_str "aあb""#;
    let unwritten = r#"let region %RegionToken u8 unwrap_ok alloc_region 8
    let bytes buf::io_bytebuf_finish_region region 5"#;
    for read in [
        r#"buf::eq &bytes "aあb""#,
        "is_ok buf::from_utf8 &bytes 1 4",
    ] {
        compile_resource_source_with_target(&borrowed_read(initialized, read), CompileTarget::Wasm)
            .expect("the verified length refers to the initialized bytes of this buffer");
        assert_compile_resource_source_reports_code(
            &borrowed_read(unwritten, read), CompileTarget::Wasm, "resource.cell.uninit",
        );
    }
}

#[test]
fn a_borrowed_slice_requires_only_its_own_bytes_and_rejects_a_gap() {
    let setup = r#"let region %RegionToken u8 unwrap_ok alloc_region 8
    let pointer %MemPtr u8 unwrap_ok region_ptr_at &region 1
    unwrap_ok store pointer 65
    let bytes buf::io_bytebuf_finish_region region 5"#;
    let valid = borrowed_read(setup, "is_ok buf::from_utf8 &bytes 1 2");
    compile_resource_source_with_target(&valid, CompileTarget::Wasm)
        .expect("a single byte is sufficient for this slice");
    for read in [
        "is_ok buf::from_utf8 &bytes 1 4",
        r#"buf::eq &bytes "aあb""#,
    ] {
        assert_compile_resource_source_reports_code(
            &borrowed_read(setup, read), CompileTarget::Wasm, "resource.cell.uninit",
        );
    }
}

#[test]
fn a_borrowed_slice_must_start_at_the_checked_offset_and_stay_below_the_limit() {
    use super::compile_resource_source_with_raw_boundary;

    let source = borrowed_read(r#"let bytes unwrap_ok buf::from_str "aあb""#, "read &bytes 1 5")
        .replace("fn main ", r#"#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/math/bool" as *
#import "alloc/string/utf8" as utf
#import "core/option" as *

fn read %fn &ByteBuf fn i32 fn i32 bool \bytes\start\end:
    if or lt start 0 or lt end start gt end buf::len bytes:
        then: false
        else:
            match buf::ptr bytes:
                Option::None: false
                Option::Some base:
                    let p mem_ptr_add base start
                    is_ok utf::string_utf8_validate_mem p sub end start

fn main "#);
    compile_resource_source_with_raw_boundary(&source, CompileTarget::Wasm)
        .expect("the checked interval is contained in the initialized prefix");
    let too_long = source.replace("read &bytes 1 5", "read &bytes 1 6");
    for invalid in [
        too_long.replace("or lt end start gt end buf::len bytes", "lt end start"),
        too_long.replace("gt end buf::len bytes", "lt end buf::len bytes"),
        source.replace("mem_ptr_add base start", "mem_ptr_add base end"),
        source.replace("mem_ptr_add base start", "mem_ptr_add base add start 1"),
    ] {
        assert_ne!(source, invalid);
        let error = compile_resource_source_with_raw_boundary(&invalid, CompileTarget::Wasm)
            .expect_err("the bounds do not prove that this interval is initialized");
        let nepl_core::CoreError::Diagnostics(diagnostics) = error else {
            panic!("expected initialization diagnostics");
        };
        let read = invalid.find("read &bytes").unwrap();
        assert!(diagnostics.iter().any(|d| d.code.as_str() == "resource.cell.uninit"
            && d.primary.span.start as usize == read), "{diagnostics:#?}");
    }
}

#[test]
fn passing_a_borrowed_interval_through_another_call_preserves_the_bound() {
    let source = borrowed_read(r#"let bytes unwrap_ok buf::from_str "aあb""#, "read &bytes")
        .replace("fn main ", r#"fn read %fn &ByteBuf bool \bytes:
    is_ok buf::from_utf8 bytes 1 4

fn main "#);
    compile_resource_source_with_target(&source, CompileTarget::Wasm)
        .expect("the constant displacement and the start argument both denote byte one");
    let gap = source.replace(
        r#"let bytes unwrap_ok buf::from_str "aあb""#,
        "let region %RegionToken u8 unwrap_ok alloc_region 8\n    \
         let bytes buf::io_bytebuf_finish_region region 5",
    );
    assert_ne!(source, gap);
    assert_compile_resource_source_reports_code(&gap, CompileTarget::Wasm, "resource.cell.uninit");
}

#[test]
fn a_borrowed_read_cannot_use_the_length_of_an_unrelated_input() {
    let source = borrowed_read(r#"let bytes unwrap_ok buf::from_str "aあb""#, r#"check &bytes "aあb""#)
        .replace("fn main ", r#"#import "core/math/i32/compare" as *
#import "alloc/string/utf8" as utf
#import "core/option" as *
#import "core/str" as text

fn check %fn &ByteBuf fn str bool \bytes\other:
    let n text::len other
    if ne buf::len bytes n:
        then: false
        else:
            match buf::ptr bytes:
                Option::None: false
                Option::Some base:
                    is_ok utf::string_utf8_validate_mem base n

fn main "#);
    let direct = source.replace("fn str bool", "fn i32 bool")
        .replace("let n text::len other", "let n other")
        .replace(r#"check &bytes "aあb""#, "check &bytes 5");
    // size は動的だが、比較が成立する経路では先頭の 1 バイトだけを読む。
    let one = |program: &str, value: &str| {
        let header = program.split_once("fn main ").unwrap().0;
        format!(r#"{header}fn main %impure fn i32 i32 \size:
    if lt size 1:
        then: 0
        else:
            let region %RegionToken u8 unwrap_ok alloc_region size
            let pointer %MemPtr u8 unwrap_ok region_ptr_at &region 0
            unwrap_ok store pointer 65
            let bytes buf::io_bytebuf_finish_region region size
            let result check &bytes {value}
            buf::free bytes
            if result 1 0
"#)
    };
    for (valid, longer, value, two_bytes) in [
        (&source, source.replace(r#"check &bytes "aあb""#, r#"check &bytes "aあbx""#), r#""a""#, r#""aa""#),
        (&direct, direct.replace("check &bytes 5", "check &bytes 6"), "1", "2"),
    ] {
        compile_resource_source_with_target(valid, CompileTarget::Wasm)
            .expect("the comparison establishes that the byte counts are equal");
        compile_resource_source_with_target(&one(valid, value), CompileTarget::Wasm)
            .expect("the other length proves an exact one-byte read");
        assert_compile_resource_source_reports_code(
            &one(valid, two_bytes), CompileTarget::Wasm, "resource.cell.uninit",
        );
        assert_ne!(valid, &longer);
        for cond in ["gt buf::len bytes n", "eq buf::len bytes n"] {
            let invalid = longer.replace("ne buf::len bytes n", cond);
            assert_ne!(longer, invalid);
            assert_compile_resource_source_reports_code(
                &invalid, CompileTarget::Wasm, "resource.cell.uninit",
            );
        }
    }
}

#[test]
fn an_append_certifies_only_the_bytes_written_through_the_borrowed_destination() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/str" as text
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuilder" as b

fn main %impure fn void i32 \void:
    let init unwrap_ok b::byte_builder_with_capacity 4
    let out unwrap_ok b::push init "Aあ"
    let bytes unwrap_ok b::finish out
    text::len unwrap_ok buf::from_utf8 bytes
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the four UTF-8 bytes fit in the reserved storage");
    let growth = source.replace("with_capacity 4", "with_capacity 1").replace(
        r#"let out unwrap_ok b::push init "Aあ""#,
        r#"let first unwrap_ok b::push init "A"
    let out unwrap_ok b::push first "あ""#,
    );
    assert_ne!(source, growth);
    compile_resource_source_with_target(&growth, CompileTarget::Wasm)
        .expect("growth preserves the first byte and the following three bytes");
    let gap = source.replace(
        r#"let out unwrap_ok b::push init "Aあ""#,
        r#"let written unwrap_ok b::push init "あ"
    let out b::byte_builder_with_len written 4"#,
    );
    assert_ne!(source, gap);
    assert_compile_resource_source_reports_code(
        &gap, CompileTarget::Wasm, "resource.cell.uninit",
    );
}

#[test]
fn repeated_byte_appends_initialize_only_the_written_prefix() {
    let source = r#"#entry main
#target core
#no_prelude
#import "alloc/io/bytebuilder" as b
#import "alloc/io/bytebuf" as buf
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/str" as text

fn main %impure fn i32 i32 \size:
    let mut state b::reserve b::byte_builder_empty size
    let mut i 0
    while lt i size:
        do:
            match state:
                Result::Err cause:
                    set state Result::Err cause
                    set i size
                Result::Ok builder:
                    set state b::push builder 65
                    set i add i 1
    let written unwrap_ok state
    let bytes unwrap_ok b::finish written
    text::len unwrap_ok buf::from_utf8 bytes
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("each successful byte store extends the initialized prefix by one");
    let gap = source.replace(
        "let bytes unwrap_ok b::finish written",
        "let claimed add b::len &written 1\n    \
         let bytes unwrap_ok b::finish b::byte_builder_with_len written claimed",
    );
    assert_ne!(source, gap);
    assert_compile_resource_source_reports_code(
        &gap, CompileTarget::Wasm, "resource.cell.uninit",
    );
}

#[test]
fn a_separator_and_a_utf8_slice_retain_their_combined_size_through_two_results() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/str" as text
#import "alloc/string/builder" as s
#import "alloc/io/bytebuilder" as b
#import "alloc/string/builder" as { StringBuilder }

fn compose %fn StringBuilder fn str Result StringBuilder StdErrorKind \builder\source:
    match s::try_append builder "/":
        Result::Ok next:
            s::try_append_slice next source 1 5
        Result::Err kind:
            Result::Err kind

fn main %impure fn void i32 \void:
    let out unwrap_ok compose s::string_builder_empty "xAあy"
    text::len unwrap_ok s::try_build out
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the separator and UTF-8 slice produce five initialized bytes");
    let gap = source.replace(
        "text::len unwrap_ok s::try_build out",
        "let raw s::string_builder_into_byte_builder out\n    \
         let oversized s::string_builder_from_byte_builder b::byte_builder_with_len raw 6\n    \
         text::len unwrap_ok s::try_build oversized",
    );
    assert_ne!(source, gap);
    assert_compile_resource_source_reports_code(
        &gap, CompileTarget::Wasm, "resource.cell.uninit",
    );
}

#[test]
fn only_the_present_payload_requires_its_owned_prefix() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/str" as text
#import "core/math/i32/compare" as *
#import "alloc/io/bytebuilder" as b
#import "alloc/string/builder" as s
#import "alloc/string/builder" as { StringBuilder }

fn component %fn StringBuilder fn str fn i32 Result StringBuilder StdErrorKind \builder\source\index:
    let separated if eq index 0:
        then: Result::Ok builder
        else: s::try_append builder "/"
    match separated:
        Result::Ok next: s::try_append_slice next source 1 5
        Result::Err kind: Result::Err kind

fn complete %fn Result StringBuilder StdErrorKind Result str StdErrorKind \out:
    match out:
        Result::Err kind: Result::Err kind
        Result::Ok builder: s::try_build builder

fn main %impure fn void i32 \void:
    let failed %Result StringBuilder StdErrorKind Result::Err StdErrorKind::InvalidOperation
    match complete failed:
        Result::Err _:
            let result component s::string_builder_empty "xAあy" 0
            text::len unwrap_ok complete result
        Result::Ok _: 0
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the error owns no buffer and the successful slice owns four bytes");
    let gap = source.replace(
        r#"let result component s::string_builder_empty "xAあy" 0"#,
        r#"let initial unwrap_ok b::byte_builder_with_capacity 6
            let filled unwrap_ok b::push_slice initial "xAあy" 1 5
            let oversized s::string_builder_from_byte_builder b::byte_builder_with_len filled 5
            let result %Result StringBuilder StdErrorKind Result::Ok oversized"#,
    );
    assert_ne!(source, gap);
    assert_compile_resource_source_reports_code(
        &gap, CompileTarget::Wasm, "resource.cell.uninit",
    );
}

#[test]
fn a_replaced_owner_requires_a_valid_prefix_after_every_iteration() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/option" as *
#import "core/str" as text
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/math/bool" as *
#import "alloc/string/builder" as s
#import "alloc/io/bytebuilder" as b
#import "alloc/string/builder" as { StringBuilder }

fn gather %fn str fn i32 Result StringBuilder StdErrorKind \source\count:
    let mut builder s::string_builder_empty
    let mut error %Option StdErrorKind none
    let mut i 0
    while and lt i count is_none error:
        do:
            set builder match s::try_append_slice builder source 1 5:
                Result::Ok next: next
                Result::Err kind:
                    set error some kind
                    s::string_builder_empty
            set i add i 1
    match error:
        Option::None: Result::Ok builder
        Option::Some kind:
            s::string_builder_free builder
            Result::Err kind

fn main %impure fn void i32 \void:
    let out unwrap_ok gather "xAあy" 2
    text::len unwrap_ok s::try_build out
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("each successful append retains the initialized slice");
    let gap = source.replace(
        "Result::Ok next: next",
        r#"Result::Ok next:
                    if eq i 0:
                        then: next
                        else:
                            let raw s::string_builder_into_byte_builder next
                            s::string_builder_from_byte_builder b::byte_builder_with_len raw 9"#,
    );
    assert_ne!(source, gap);
    assert_compile_resource_source_reports_code(
        &gap, CompileTarget::Wasm, "resource.cell.uninit",
    );
}

#[test]
fn a_loop_preserves_the_callers_prefix_only_after_every_update() {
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

fn extend %fn StringBuilder fn i32 StringBuilder \input\count:
    let mut out input
    let mut i 0
    while lt i count:
        do:
            set out s::sb_append out "x"
            set i add i 1
    out

fn main %impure fn void i32 \void:
    let prefix s::sb_append s::string_builder_empty "s"
    let out extend prefix 2
    text::len s::sb_build out
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the incoming byte and both appends are initialized");
    let missing_input = source.replace(
        r#"let prefix s::sb_append s::string_builder_empty "s""#,
        r#"let raw unwrap_ok b::byte_builder_with_capacity 8
    let prefix s::string_builder_from_byte_builder b::byte_builder_with_len raw 1"#,
    ).replace("extend prefix 2", "extend prefix 0");
    let missing_update = source.replace(
        r#"set out s::sb_append out "x""#,
        r#"let next s::sb_append out "x"
            set out if eq i 0:
                then: next
                else:
                    let raw s::string_builder_into_byte_builder next
                    s::string_builder_from_byte_builder b::byte_builder_with_len raw 4"#,
    );
    let excessive_read = source.replace(
        "text::len s::sb_build out",
        r#"let raw s::string_builder_into_byte_builder out
    let enlarged s::string_builder_from_byte_builder b::byte_builder_with_len raw 4
    text::len s::sb_build enlarged"#,
    );
    for gap in [missing_input, missing_update, excessive_read] {
        assert_ne!(source, gap);
        assert_compile_resource_source_reports_code(
            &gap, CompileTarget::Wasm, "resource.cell.uninit",
        );
    }
}

#[test]
fn an_index_borrowed_before_a_builder_move_cannot_extend_the_initialized_range() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/field" as field
#import "core/result" as *
#import "core/str" as text
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "alloc/io/bytebuilder" as b
#import "alloc/string/builder" as s
#import "alloc/string/builder" as { StringBuilder }

struct Request:
    builder %StringBuilder
    index %i32

fn extend %fn StringBuilder fn i32 StringBuilder \input\start:
    let mut out input
    let mut i start
    while lt i 3:
        do:
            set out s::sb_append out "x"
            set i add i 1
    out

fn main %impure fn void i32 \void:
    let empty s::string_builder_from_byte_builder unwrap_ok b::byte_builder_with_capacity 8
    let request Request s::sb_append empty "s" 0
    let start add *field::get_ref &request "index" 1
    let out extend field::get request "builder" start
    text::len s::sb_build out
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the initial byte and the two appended bytes are initialized");
    let gap = source.replace(
        "    text::len s::sb_build out",
        r#"    let raw s::string_builder_into_byte_builder out
    let invalid s::string_builder_from_byte_builder b::byte_builder_with_len raw 4
    text::len s::sb_build invalid"#,
    );
    assert_ne!(source, gap);
    assert_compile_resource_source_reports_code(
        &gap, CompileTarget::Wasm, "resource.cell.uninit",
    );
}

#[test]
fn a_scalar_callback_can_append_to_an_incoming_success_payload() {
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

fn label %fn i32 str \i:
    if eq i 0 "x" "y"

fn extend %fn StringBuilder fn i32 fn fn i32 str Result StringBuilder StdErrorKind \input\count\emit:
    let mut out %Result StringBuilder StdErrorKind Result::Ok input
    let mut i 0
    while lt i count:
        do:
            let text emit i
            set out match out:
                Result::Err e: Result::Err e
                Result::Ok builder: s::try_append builder text
            set i add i 1
    out

fn main %impure fn void i32 \void:
    let prefix s::sb_append s::string_builder_empty "s"
    let out unwrap_ok extend prefix 2 @label
    text::len s::sb_build out
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("each successful callback append preserves the current payload");
}

#[test]
fn a_conditional_append_preserves_used_bytes_but_not_spare_capacity() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/str" as text
#import "alloc/string/builder" as s
#import "alloc/io/bytebuilder" as b
#import "nm/html_escape" as html
#import "alloc/encoding/json/escape" as json

fn main %fn void i32 \void:
    let _ text::len s::sb_build html::escape s::string_builder_empty "z<y" 1 3
    let _ text::len json::quote "a"
    let out json::quote s::string_builder_empty "a"
    text::len s::sb_build out
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the length remains initialized when the buffer grows");
    let gap = source.replace(
        "text::len s::sb_build out",
        r#"let raw s::string_builder_into_byte_builder out
    let enlarged s::string_builder_from_byte_builder b::byte_builder_with_len raw 5
    text::len s::sb_build enlarged"#,
    );
    assert_ne!(source, gap);
    assert_compile_resource_source_reports_code(&gap, CompileTarget::Wasm, "resource.cell.uninit");
}

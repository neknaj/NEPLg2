# bytebuf_result.n.md

## io_bytebuf_result_roundtrip_preserves_bytes

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"io_bytebuf_result_roundtrip_preserves_bytes\" count=1 failed=0\nassertion index=0 status=ok kind=bool label=\"roundtrip preserves bytes\" expected=\"true\" actual=\"true\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std

#import "alloc/io" as *
#import "alloc/string" as *
#import "core/result" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let ok %bool match io_bytebuf_from_str_result "A\x00B":
        Result::Ok bytes:
            match io_bytebuf_to_str_result bytes:
                Result::Ok text:
                    eq text "A\x00B"
                Result::Err _e:
                    false
        Result::Err _e:
            false
    let report:
        test_report_new "io_bytebuf_result_roundtrip_preserves_bytes"
        |> test_report_push assert "roundtrip preserves bytes" ok
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## io_bytebuf_to_str_result_accepts_empty_buffer

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"io_bytebuf_to_str_result_accepts_empty_buffer\" count=1 failed=0\nassertion index=0 status=ok kind=bool label=\"empty buffer to empty string\" expected=\"true\" actual=\"true\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std

#import "alloc/io" as *
#import "alloc/string" as *
#import "core/result" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let ok %bool match io_bytebuf_to_str_result io_bytebuf_empty:
        Result::Ok text:
            eq text ""
        Result::Err _e:
            false
    let report:
        test_report_new "io_bytebuf_to_str_result_accepts_empty_buffer"
        |> test_report_push assert "empty buffer to empty string" ok
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## io_bytebuf_to_str_result_accepts_finished_zero_length_region

neplg2:test
exit_code: 0
```neplg2
#entry main
#indent 4
#target wasm

#import "alloc/io" as *
#import "alloc/string" as *
#import "core/mem" as *
#import "core/result" as *

fn main %fn void i32 \void:
    match alloc_region<u8> 1:
        Result::Ok region:
            let bytes io_bytebuf_finish_region region 0
            match io_bytebuf_to_str_result bytes:
                Result::Ok text:
                    if eq text "" 0 1
                Result::Err _:
                    2
        Result::Err _:
            3
```

## byte_builder_len_and_cap_preserve_the_builder

neplg2:test
exit_code: 0
```neplg2
#entry main
#indent 4
#target wasm

#import "alloc/io" as *
#import "alloc/string" as *
#import "core/math" as *
#import "core/result" as *

fn main %fn void i32 \void:
    match byte_builder_with_capacity 8:
        Result::Err _:
            1
        Result::Ok initial:
            let size cap &initial
            let start len &initial
            match initial |> byte_builder_push_str "あ":
                Result::Err e:
                    byte_builder_error_free e
                    2
                Result::Ok filled:
                    let used len &filled
                    let capacity cap &filled
                    let same eq used byte_builder_len &filled
                    byte_builder_free filled
                    let length_ok and eq start 0 eq used len "あ"
                    let capacity_ok and ge size 8 eq capacity size
                    if and same and length_ok capacity_ok 0 3
```

## io_bytebuf_to_str_result_reports_invalid_utf8

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"io_bytebuf_to_str_result_reports_invalid_utf8\" count=1 failed=0\nassertion index=0 status=ok kind=bool label=\"invalid utf8 reports error\" expected=\"true\" actual=\"true\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std

#import "alloc/diag/error" as *
#import "alloc/io" as *
#import "alloc/string" as *
#import "core/result" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let ok %bool match byte_builder_new:
        Result::Ok b0:
            match byte_builder_push_u8 b0 255:
                Result::Ok b1:
                    match byte_builder_finish b1:
                        Result::Ok bytes:
                            match io_bytebuf_to_str_result bytes:
                                Result::Ok _text:
                                    false
                                Result::Err kind:
                                    eq std_error_kind_str kind "InvalidUtf8"
                        Result::Err e:
                            byte_builder_error_free e
                            false
                Result::Err e:
                    byte_builder_error_free e
                    false
        Result::Err kind:
            false
    let report:
        test_report_new "io_bytebuf_to_str_result_reports_invalid_utf8"
        |> test_report_push assert "invalid utf8 reports error" ok
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## std_io_text_read_propagates_bytebuf_result

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"std_io_text_read_propagates_bytebuf_result\" count=1 failed=0\nassertion index=0 status=ok kind=bool label=\"text read propagates bytebuf result\" expected=\"true\" actual=\"true\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std

#import "alloc/diag/error" as *
#import "alloc/io" as *
#import "alloc/string" as *
#import "core/result" as *
#import "std/io" as *
#import "std/iotarget" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let ok %bool match read ReadStream::Text "abc":
        Result::Ok bytes:
            match io_bytebuf_to_str_result bytes:
                Result::Ok text:
                    eq text "abc"
                Result::Err _e:
                    false
        Result::Err _e:
            false
    let report:
        test_report_new "std_io_text_read_propagates_bytebuf_result"
        |> test_report_push assert "text read propagates bytebuf result" ok
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## fs_bytes_to_string_result_reports_invalid_utf8

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"fs_bytes_to_string_result_reports_invalid_utf8\" count=2 failed=0\nassertion index=0 status=ok kind=str_eq label=\"fs invalid utf8 typed kind\" expected=\"InvalidUtf8\" actual=\"InvalidUtf8\" message=\"\"\nassertion index=1 status=ok kind=eq_i32 label=\"fs invalid utf8 errno projection\" expected=\"84\" actual=\"84\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std

#import "alloc/io" as *
#import "std/fs" as *
#import "core/result" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let kind_name %str match byte_builder_new:
        Result::Ok b0:
            match byte_builder_push_u8 b0 255:
                Result::Ok b1:
                    match byte_builder_finish b1:
                        Result::Ok bytes:
                            match fs_bytes_to_string_result bytes:
                                Result::Ok _text:
                                    "Ok"
                                Result::Err e:
                                    fs_error_kind_name fs_error_kind &e
                        Result::Err e:
                            byte_builder_error_free e
                            "BuilderError"
                Result::Err e:
                    byte_builder_error_free e
                    "BuilderError"
        Result::Err _e:
            "BuilderError"
    let errno %i32 fs_error_to_errno fs_error_from_std_error FsOperation::BytesToString StdErrorKind::InvalidUtf8
    let report:
        test_report_new "fs_bytes_to_string_result_reports_invalid_utf8"
        |> test_report_push assert_str_eq "fs invalid utf8 typed kind" "InvalidUtf8" kind_name
        |> test_report_push assert_eq_i32 "fs invalid utf8 errno projection" 84 errno
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## io_bytebuf_rejects_raw_memptr_ownership_forging

neplg2:test[compile_fail]
diag_codes: resolve.identifier.undefined
```neplg2
#entry main
#indent 4
#target std

#import "alloc/io" as *

fn main %impure fn void i32 \void:
    let _buf %ByteBuf io_bytebuf_from_owned_ptr 0 1
    0
```

## stream_bytes_result_roundtrip_preserves_bytes

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "test_report name=\"stream_bytes_result_roundtrip_preserves_bytes\" count=1 failed=0\nassertion index=0 status=ok kind=bool label=\"stream byte roundtrip preserves bytes\" expected=\"true\" actual=\"true\" message=\"\"\n"
```neplg2
#entry main
#indent 4
#target std

#import "alloc/string" as *
#import "core/result" as *
#import "std/streamio" as *
#import "std/test" as *

fn main %impure fn void i32 \void:
    let ok %bool match stream_bytes_from_str_result "CD":
        Result::Ok bytes:
            match stream_bytes_to_str_result bytes:
                Result::Ok text:
                    eq text "CD"
                Result::Err _e:
                    false
        Result::Err _e:
            false
    let report:
        test_report_new "stream_bytes_result_roundtrip_preserves_bytes"
        |> test_report_push assert "stream byte roundtrip preserves bytes" ok
    let shown test_report_print_stdout report
    test_report_exit_code shown
```

## from_utf8_checks_a_borrowed_range_before_copying

neplg2:test
ret: 4
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/test" as *
#import "core/result" as *
#import "core/option" as *
#import "core/str" as *
#import "core/traits/copy" as *
#import "alloc/diag/error/types" as *
#import "alloc/io/bytebuf" as *

fn invalid_boundary %fn Result str StdErrorKind bool \value:
    match value:
        Result::Err reason:
            match reason:
                StdErrorKind::InvalidUtf8:
                    true
                _:
                    false
        Result::Ok _:
            false

fn invalid_range %fn Result str StdErrorKind bool \value:
    match value:
        Result::Err reason:
            match reason:
                StdErrorKind::IndexOutOfBounds:
                    true
                _:
                    false
        Result::Ok _:
            false

fn main %fn void i32 \void:
    let buf unwrap_ok io_bytebuf_from_str_result "xあ\x00y"
    let text &buf |> from_utf8 1 5 |> unwrap_ok
    assert invalid_boundary from_utf8 &buf 1 3
    assert invalid_boundary from_utf8 &buf 2 4
    assert invalid_range from_utf8 &buf -1 3
    assert invalid_range from_utf8 &buf 4 3
    assert invalid_range from_utf8 &buf 0 2147483647
    assert eq "" unwrap_ok from_utf8 &buf 6 6
    assert eq 6 io_bytebuf_len &buf
    assert eq 121 unwrap_or io_bytebuf_byte_at &buf 5 -1
    io_bytebuf_free buf
    assert eq text "あ\x00"
    let empty io_bytebuf_empty
    assert eq "" unwrap_ok from_utf8 &empty 0 0
    assert invalid_range from_utf8 &empty 1 1
    io_bytebuf_free empty
    len text
```

# streamio facade

## stdout_text_writer_via_common_write

neplg2:test
stdout: "stream text\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let sent:
        open WriteStream::Stdio
        |> write "stream text\n"
        |> flush
        |> close
    match sent:
        Result::Ok _: 0
        Result::Err e:
            discard e
            1
```

## stdout_binary_writer_roundtrip

neplg2:test
stdout: "AB\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "alloc/io/bytebuf" as { ByteBuf }
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let bytes0 %ByteBuf unwrap_ok from_str "AB\n"
    let sent:
        open WriteStream::Stdio
        |> write bytes0
        |> flush
        |> close
    match sent:
        Result::Ok _: 0
        Result::Err e:
            discard e
            1
```

## stdout_binary_writer_preserves_nul

neplg2:test
```neplg2
#entry main
#indent 4
#target std

#import "core/result" as *
#import "alloc/io/bytebuf" as { ByteBuf }
#import "std/streamio" as *
#import "std/test" as *
#import "alloc/string" as *

fn main %impure fn void i32 \void:
    let bytes0 %ByteBuf unwrap_ok from_str "A\x00B\n"
    let text %str unwrap_ok from_utf8 bytes0
    if eq text "A\x00B\n" 0 1
```


## stream_writer_text_and_i32

neplg2:test
stdout: "sum=42\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let sent:
        open WriteStream::Stdio
        |> write "sum="
        |> writeln 42
        |> flush
        |> close
    match sent:
        Result::Ok _: 0
        Result::Err e:
            discard e
            1
```

## stream_writer_space_and_i64

neplg2:test
stdout: "1 2\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/iotarget" as *
#import "core/cast" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let sent:
        open WriteStream::Stdio
        |> write 1
        |> write " "
        |> writeln %i64 cast 2
        |> flush
        |> close
    match sent:
        Result::Ok _: 0
        Result::Err e:
            discard e
            1
```

## stdin_binary_reader_to_stdout

neplg2:test
stdin: "line1\nline2"
stdout: "line1\nline2"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "alloc/io/bytebuf" as { ByteBuf }
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match %Result ByteBuf StdErrorKind read StdinStream unit:
        Result::Ok bytes:
            match write StdoutStream unit bytes:
                Result::Ok out:
                    match flush out:
                        Result::Ok _:
                            0
                        Result::Err _e:
                            1
                Result::Err _e:
                    1
        Result::Err _e:
            1
```

## stdin_text_reader_via_common_read

neplg2:test
stdin: "text via read"
stdout: "text via read"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match %Result str StdErrorKind read StdinStream unit:
        Result::Ok text:
            match write StdoutStream unit text:
                Result::Ok out:
                    match flush out:
                        Result::Ok _:
                            0
                        Result::Err _e:
                            1
                Result::Err _e:
                    1
        Result::Err _e:
            1
```

## text_literal_stream_reads_like_other_streams

neplg2:test
stdout: "literal stream"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let input %ReadStream ReadStream::Text "literal stream"
    let in_stream %TextInputStream TextInputStream "literal stream"
    let text0 %Result str StdErrorKind read in_stream
    match text0:
        Result::Ok text:
            match write StdoutStream unit text:
                Result::Ok out:
                    match flush out:
                        Result::Ok _:
                            0
                        Result::Err _e:
                            1
                Result::Err _e:
                    1
        Result::Err _e:
            1
```

## stream_scanner_reads_numbers

neplg2:test[normalize_newlines]
stdin: "10 -20 +30 4.5\n"
stdout: "10\n-20\n30\n4.500000\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/streamio/scanner/state" as { StreamScanner }
#import "std/iotarget" as *
#import "core/result" as *
fn main %impure fn void i32 \void:
    let input %ReadStream ReadStream::Stdio;
    let output %WriteStream WriteStream::Stdio;
    let sc %StreamScanner unwrap_ok open input;
    let a %i32 read &sc;
    let b %i32 read &sc;
    let c %i64 read &sc;
    let d %f64 read &sc;
    close sc;
    let sent:
        open output
        |> writeln a
        |> writeln b
        |> writeln c
        |> writeln d
        |> flush
        |> close
    match sent:
        Result::Ok _: 0
        Result::Err e:
            discard e
            1
```

## stream_scanner_reads_unsigned_numbers

neplg2:test[normalize_newlines]
stdin: "4294967295 18446744073709551615\n"
stdout: "4294967295\n18446744073709551615\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/streamio/scanner/state" as { StreamScanner }
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let input %ReadStream ReadStream::Stdio;
    let output %WriteStream WriteStream::Stdio;
    let sc %StreamScanner unwrap_ok open input;
    let a %u32 read &sc;
    let b %u64 read &sc;
    close sc;
    let sent:
        open output
        |> writeln a
        |> writeln b
        |> flush
        |> close
    match sent:
        Result::Ok _: 0
        Result::Err e:
            discard e
            1
```

## stream_scanner_skips_bom_and_token

neplg2:test[normalize_newlines]
stdin: "\ufeffabc 42\n"
stdout: "abc\n42\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/streamio/scanner/state" as { StreamScanner }
#import "std/iotarget" as *
#import "std/stdio" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let input %ReadStream ReadStream::Stdio;
    let sc %StreamScanner unwrap_ok open input;
    let token %str read &sc;
    let value %i32 read &sc;
    close sc;
    print token;
    println "";
    println value;
    0
```

## stream_scanner_rejects_invalid_utf8_token_bytes

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/streamio/scanner/error" as { StreamScannerError }
#import "std/streamio/scanner/state" as { StreamScanner }
#import "std/iotarget" as *
#import "std/test" as *
#import "alloc/io" as *
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let mut checks checks_new
    match io_bytebuf_alloc_region 1:
        Result::Err _e:
            set checks checks_push checks Result::Err "alloc failed"
        Result::Ok region:
            let data %MemPtr u8 io_bytebuf_region_ptr &region
            match store data 128:
                Result::Err e:
                    match dealloc_region region:
                        Result::Ok _:
                            unit
                        Result::Err _e:
                            unit
                    set checks checks_push checks Result::Err e
                Result::Ok _:
                    let sc %StreamScanner unwrap_ok open ReadStream::Bytes io_bytebuf_finish_region region 1
                    let token %Result str StreamScannerError read_result &sc
                    let invalid_utf8:
                        match token:
                            Result::Ok _text:
                                assert "invalid utf8 is rejected" false
                            Result::Err e:
                                match e:
                                    StreamScannerError::InvalidUtf8:
                                        assert "invalid utf8 is rejected" true
                                    _:
                                        assert "invalid utf8 is rejected" false
                    close sc
                    set checks checks_push checks invalid_utf8
    let shown checks_print_report checks
    checks_exit_code shown
```

## stream_scanner_reports_malformed_number

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/streamio/scanner/error" as { StreamScannerError }
#import "std/streamio/scanner/state" as { StreamScanner }
#import "std/iotarget" as *
#import "std/test" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let sc %StreamScanner unwrap_ok open ReadStream::Text "-"
    let parsed %Result i32 StreamScannerError read_result &sc
    let check:
        match parsed:
            Result::Ok _value:
                assert "sign-only integer is malformed" false
            Result::Err e:
                match e:
                    StreamScannerError::MalformedToken:
                        assert "sign-only integer is malformed" true
                    _:
                        assert "sign-only integer is malformed" false
    close sc
    let shown checks_print_report checks_push checks_new check
    checks_exit_code shown
```

## stream_writer_reports_unsupported_target

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: mlstr:
    ##: Checked [ok]
    ##: [0] ok
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/iotarget" as *
#import "std/test" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let opened %Result StreamWriter StreamWriterError open WriteStream::Fs
    let check:
        match opened:
            Result::Ok w:
                discard w
                assert "unsupported write target is typed error" false
            Result::Err e:
                let reason kind &e
                discard e
                match reason:
                    StreamWriterErrorKind::UnsupportedTarget:
                        assert "unsupported write target is typed error" true
                    _:
                        assert "unsupported write target is typed error" false
    let shown checks_print_report checks_push checks_new check
    checks_exit_code shown
```

## stream_scanner_rejects_unsupported_read_type

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let input %ReadStream ReadStream::Text "true";
    let sc %StreamScanner unwrap_ok open input;
    let value %bool read &sc;
    close sc;
    if value 0 1
```

## stream_scanner_read_requires_borrowed_handle

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let input %ReadStream ReadStream::Text "1";
    let sc %StreamScanner unwrap_ok open input;
    let value %i32 read sc;
    close sc;
    value
```

## stdout_binary_writer_pipe_data_to_target

neplg2:test
stdout: "CD\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "alloc/io/bytebuf" as { ByteBuf }
#import "std/iotarget" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let output %WriteStream WriteStream::Stdio
    let bytes0 %ByteBuf unwrap_ok from_str "CD\n"
    let sent:
        open output
        |> write bytes0
        |> flush
        |> close
    match sent:
        Result::Ok _: 0
        Result::Err e:
            discard e
            1
```

## stream_scanners_can_coexist

neplg2:test[normalize_newlines]
stdout: "13\n24\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "std/streamio/scanner/state" as { StreamScanner }
#import "std/iotarget" as *
#import "core/math" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let left %StreamScanner unwrap_ok open ReadStream::Text "10 3"
    let right %StreamScanner unwrap_ok open ReadStream::Text "20 4"
    let a %i32 read &left
    let b %i32 read &left
    let c %i32 read &right
    let d %i32 read &right
    close left;
    close right;
    let sent:
        open WriteStream::Stdio
        |> writeln add a b
        |> writeln add c d
        |> flush
        |> close
    match sent:
        Result::Ok _: 0
        Result::Err e:
            discard e
            1
```

## stream_scanner_result_overloads_consume_one_value_each

数値 6 型と文字列を同じ入力から順に読み取る。受け取り側の期待型が `unwrap_ok` を通して `read_result` に伝わることと、`f32` の読み取りが次の値を消費しないことを確認する。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "-12\n34\n-56\n78\n12.500000\n2.500000\ndone\n7.500000\n8\n"
```neplg2
#entry main
#target std
#import "core/result" as *
#import "std/iotarget" as *
#import "std/streamio" as *

fn main %impure fn void i32 \void:
    let sc unwrap_ok open ReadStream::Text "-12 +34 -56 +78 1.25e1 2.5 done 7.5 8"
    let a %i32 unwrap_ok read_result &sc
    let b %u32 unwrap_ok read_result &sc
    let c %i64 unwrap_ok read_result &sc
    let d %u64 unwrap_ok read_result &sc
    let e %f32 unwrap_ok read_result &sc
    let f %f64 unwrap_ok read_result &sc
    let word %str unwrap_ok read_result &sc
    let g %f32 read &sc
    let h %i32 read &sc
    close sc
    let sent:
        open WriteStream::Stdio
        |> writeln a
        |> writeln b
        |> writeln c
        |> writeln d
        |> writeln e
        |> writeln f
        |> writeln word
        |> writeln g
        |> writeln h
        |> close
    match sent:
        Result::Ok _: 0
        Result::Err err:
            discard err
            1
```

## stream_scanner_failure_preserves_the_owner_and_token_start

符号なし整数の負号と指数部の欠落を検出した場合、空白を除いた先頭位置に留まる。別の型で同じ入力を読み直し、数値に続く文字と末尾の空白も確認する。位置の単位はバイトである。

neplg2:test[stdio, normalize_newlines]
exit_code: 0
stdout: "MalformedToken\n2\n0\n-7\nMalformedToken\n6\n0.000000\n1e+\n2.500000\n13\nX\nEof\n17\n0\n"
```neplg2
#entry main
#target std
#import "core/result" as *
#import "std/iotarget" as *
#import "std/streamio" as *
#import "std/streamio/scanner/state" as { stream_scanner_load_pos_result }

fn main %impure fn void i32 \void:
    let sc unwrap_ok open ReadStream::Text "  -7  1e+ 2.5X   "
    let sign match %Result u32 StreamScannerError read_result &sc:
        Result::Ok _: "Ok"
        Result::Err err: stream_scanner_error_name err
    let sign_pos unwrap_ok stream_scanner_load_pos_result &sc
    let zero %u64 read &sc
    let signed %i64 read &sc
    let exponent match %Result f32 StreamScannerError read_result &sc:
        Result::Ok _: "Ok"
        Result::Err err: stream_scanner_error_name err
    let exponent_pos unwrap_ok stream_scanner_load_pos_result &sc
    let zero_float %f64 read &sc
    let original %str read &sc
    let fraction %f32 read &sc
    let suffix_pos unwrap_ok stream_scanner_load_pos_result &sc
    let suffix %str read &sc
    let end match %Result i32 StreamScannerError read_result &sc:
        Result::Ok _: "Ok"
        Result::Err err: stream_scanner_error_name err
    let end_pos unwrap_ok stream_scanner_load_pos_result &sc
    let empty %i32 read &sc
    close sc
    let sent:
        open WriteStream::Stdio
        |> writeln sign
        |> writeln sign_pos
        |> writeln zero
        |> writeln signed
        |> writeln exponent
        |> writeln exponent_pos
        |> writeln zero_float
        |> writeln original
        |> writeln fraction
        |> writeln suffix_pos
        |> writeln suffix
        |> writeln end
        |> writeln end_pos
        |> writeln empty
        |> close
    match sent:
        Result::Ok _: 0
        Result::Err err:
            discard err
            1
```

## stream_scanner_number_module_exposes_integer_and_float_overloads

neplg2:test
ret: 0
```neplg2
#entry main
#target std
#import "core/math" as *
#import "core/result" as *
#import "std/iotarget" as *
#import "std/streamio/scanner" as { open, close }
#import "std/streamio/scanner/number" as number

fn main %impure fn void i32 \void:
    let sc unwrap_ok open ReadStream::Text "4 1.25 5"
    let first %i32 number::read &sc
    let middle %f32 unwrap_ok number::read_result &sc
    let last %i32 number::read &sc
    close sc
    if and eq middle 1.25 eq add first last 9 0 1
```

## stream_scanner_rejects_unsupported_result_type

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target std
#import "core/result" as *
#import "std/iotarget" as *
#import "std/streamio/scanner" as *

fn main %impure fn void i32 \void:
    let sc unwrap_ok open ReadStream::Text "true"
    let value %Result bool StreamScannerError read_result &sc
    close sc
    match value:
        Result::Ok _: 0
        Result::Err _: 1
```

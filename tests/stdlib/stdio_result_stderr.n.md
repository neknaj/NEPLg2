# stdio Result stderr

## stderr_stream_write_str_separates_stdout

neplg2:test[normalize_newlines]
stdout: "artifact\n"
stderr: "diagnostic\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/streamio" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match write StdoutStream unit "artifact\n":
        Result::Ok out:
            match flush out:
                Result::Ok _:
                    match write StderrStream unit "diagnostic\n":
                        Result::Ok err:
                            match flush err:
                                Result::Ok _:
                                    0
                                Result::Err _e:
                                    4
                        Result::Err _e:
                            3
                Result::Err _e:
                    2
        Result::Err _e:
            1
```

## io_facade_write_stderr_target

neplg2:test[normalize_newlines]
stdout: "json\n"
stderr: "error: bad input\n"
```neplg2
#entry main
#indent 4
#target std

#import "std/io" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match writeln WriteStream::Stdio "json":
        Result::Ok out:
            match writeln WriteStream::Stderr "error: bad input":
                Result::Ok err:
                    match flush out:
                        Result::Ok _:
                            match flush err:
                                Result::Ok _:
                                    0
                                Result::Err _e:
                                    5
                        Result::Err _e:
                            4
                Result::Err _e:
                    3
        Result::Err _e:
            2
```

## stdio_write_invalid_fd_returns_io_error

neplg2:test
```neplg2
#entry main
#indent 4
#target std

#import "std/stdio" as *
#import "alloc/diag/error" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match write_fd 9999 "x":
        Result::Ok _:
            1
        Result::Err kind:
            match kind:
                StdErrorKind::IoError: 0
                _: 2
```

## 標準出力と標準エラー出力は文字列とバイト列を受け取る

neplg2:test[normalize_newlines]
stdout: "AあB"
stderr: "EいF"
exit_code: 0
```neplg2
#entry main
#target std
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "std/stdio" as *

fn main %impure fn void i32 \void:
    unwrap_ok write_stdout "A"
    unwrap_ok write_stderr "E"
    unwrap_ok from_str "あ" |> write_stdout |> unwrap_ok
    unwrap_ok from_str "い" |> write_stderr |> unwrap_ok
    print unwrap_ok from_str "B"
    eprint unwrap_ok from_str "F"
    0
```

## ファイル記述子への 1 バイト出力と整数の十進表記を区別する

neplg2:test[normalize_newlines]
stdout: "321AA"
stderr: "文字列とバイト列"
exit_code: 0
```neplg2
#entry main
#target std
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "std/stdio" as *

fn main %impure fn void i32 \void:
    print 321
    print_byte 321
    unwrap_ok write_fd 1 321
    unwrap_ok write_fd 2 "文字列"
    unwrap_ok write_fd 2 unwrap_ok from_str "とバイト列"
    0
```

## 有効範囲を超える出力を拒否し、借用したバッファを保持する

neplg2:test[normalize_newlines]
stdout: "ab"
stderr: "abc"
exit_code: 0
```neplg2
#entry main
#target std
#import "alloc/diag/error" as *
#import "alloc/io/bytebuilder" as bytes
#import "core/result" as *
#import "std/stdio/write/fd" as *

fn main %impure fn void i32 \void:
    match bytes::push bytes::byte_builder_empty "abc":
        Result::Err e:
            bytes::free e
            1
        Result::Ok builder:
            let cause unwrap_err write_fd_prefix 1 &builder 4
            unwrap_ok write_fd_prefix 1 &builder 2
            unwrap_ok write_fd_prefix 2 &builder bytes::len &builder
            bytes::free builder
            match cause:
                StdErrorKind::InvalidOperation: 0
                _: 2
```

## 出力が失敗しても入力バッファの所有権は戻らない

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target std
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "std/stdio/write" as *

fn main %impure fn void i32 \void:
    let bytes unwrap_ok from_str "data"
    let _ write_fd 9999 bytes
    let _ write_stdout bytes
    0
```

## 標準出力への整数の書き込みには表現の指定を要する

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target std
#import "std/stdio/write" as *

fn main %impure fn void i32 \void:
    let _ write_stdout 65
    0
```

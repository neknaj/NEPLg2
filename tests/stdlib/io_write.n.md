# ファイル記述子への出力

## 標準出力用の API とファイル用の API を同時に利用できる

neplg2:test
ret: 0
stdout: "AあB"
```neplg2
#entry main
#indent 4
#target std
#import "std/stdio/write/fd" as console
#import "std/fs/write/fd" as file
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    match console::stdio_write_fd_str_result 1 "A":
        Result::Err _:
            1
        Result::Ok _:
            match file::fs_write_fd_bytes_raw_errno 1 io_bytebuf_from_str "あB":
                Result::Ok _:
                    0
                Result::Err _:
                    2
```

## 利用側がアドレスと長さを別々に指定できない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#target std
#import "std/io/write" as output

fn main %impure fn void i32 \void:
    output::write_span 1 0 1
```

## 1 回の書き込みに用いる作業領域は呼び出し元に公開しない

neplg2:test[compile_fail]
diag_code: resolve.identifier.undefined
```neplg2
#entry main
#target std
#import "std/io/write" as output

fn main %impure fn void i32 \void:
    output::write_once 1 0 0 1
```

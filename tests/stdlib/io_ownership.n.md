# 入出力ストリームの所有権

## io_unsupported_write_releases_bytes

neplg2:test
ret: 17
```neplg2
#entry main
#target std
#import "std/io" as *
#import "alloc/io" as *
#import "core/result" as *
#import "alloc/diag/error" as *

fn main %impure fn void i32 \void:
    let bytes io_bytebuf_from_str "abc"
    match write WriteStream::Fs bytes:
        Result::Err kind:
            match kind:
                StdErrorKind::IoError:
                    17
                _:
                    1
        Result::Ok _:
            2
```

## io_close_unread_bytes

neplg2:test
ret: 19
```neplg2
#entry main
#target std
#import "std/streamio" as *
#import "alloc/io" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let input open (io_bytebuf_from_str "abc")
    match close input:
        Result::Ok _:
            19
        Result::Err _:
            1
```

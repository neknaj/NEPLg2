# ByteBuilder の長さと容量

## 確保上限を超える予約に失敗した後も同じバイト列に追記できる

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/result" as *
#import "core/test" as *

fn main %fn void i32 \void:
    let buffer unwrap_ok byte_builder_with_capacity 4
    let prefix unwrap_ok push buffer "AB"
    let error unwrap_err reserve prefix 2147483647
    let exceeded match error_kind &error:
        StdErrorKind::CapacityExceeded: true
        _: false
    let original byte_builder_error_builder error
    assert exceeded
    assert eq len &original 2
    assert eq cap &original 4
    let output unwrap_ok finish unwrap_ok push original "CD"
    let preserved eq &output "ABCD"
    free output
    if preserved 0 1
```

## 不正な長さを保持したまま処理を拒否し、元の長さに戻すと再利用できる

試験用に容量を超える長さを指定する。0 バイトの操作と確定処理が、領域を変更せずにビルダーを返すことを検査する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/result" as *
#import "core/test" as *

fn recover %fn ByteBuilderError ByteBuilder \error:
    let invalid match error_kind &error:
        StdErrorKind::InvalidOperation: true
        _: false
    let original byte_builder_error_builder error
    assert invalid
    assert eq len &original 5
    assert eq cap &original 4
    original

fn main %fn void i32 \void:
    let buffer unwrap_ok byte_builder_with_capacity 4
    let prefix unwrap_ok push buffer "A"
    let invalid byte_builder_with_len prefix 5
    let retained recover unwrap_err reserve invalid 0
    let pending recover unwrap_err remove_prefix retained 0
    let rejected recover unwrap_err finish pending
    let restored byte_builder_with_len rejected 1
    let output unwrap_ok finish unwrap_ok push restored "BCD"
    let preserved eq &output "ABCD"
    free output
    if preserved 0 1
```

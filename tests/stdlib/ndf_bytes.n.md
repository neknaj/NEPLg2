# NDF/1 のバイト列

## UTF-8 として不正なバイトをそのまま保持する

内容の `00 ff 80` に対する符号列は `82 06 43 00 ff 80` となる。内容の先頭は位置 3、末尾の次は位置 6 である。復号後に符号列を解放しても、元の入力と復号結果は独立して使用できる。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/encoding/ndf/bytes" as ndf
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuilder" as *
#import "core/test" as *
#import "core/result" as *

fn main %fn void i32 \void:
    let source:
        byte_builder_empty
        |> push 0 |> unwrap_ok
        |> push 255 |> unwrap_ok
        |> push 128 |> unwrap_ok
        |> finish |> unwrap_ok
    let wire unwrap_ok ndf::encode &source
    let range unwrap_ok ndf::inspect &wire
    assert_eq 3 range.start
    assert_eq 6 range.end
    assert_eq 6 buf::len &wire
    assert_eq 0x82 buf::byte_at_or &wire 0 -1
    assert_eq 0x06 buf::byte_at_or &wire 1 -1
    assert_eq 0x43 buf::byte_at_or &wire 2 -1
    assert_eq 0 buf::byte_at_or &wire 3 -1
    assert_eq 255 buf::byte_at_or &wire 4 -1
    assert_eq 128 buf::byte_at_or &wire 5 -1
    let copy unwrap_ok ndf::decode &wire
    buf::free wire
    assert buf::eq &source &copy
    buf::free source
    assert_eq 255 buf::byte_at_or &copy 1 -1
    buf::free copy
    1
```

## 長さの境界で最短のヘッダを選択する

内容を 0、23、24、255、256、65535、65536 バイトとする。各境界で手計算したヘッダと全バイトを照合する。長さ 256 は `59 01 00`、65536 は `5a 00 01 00 00` と記録する。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/encoding/ndf/bytes" as ndf
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "alloc/io/bytebuilder" as *
#import "core/math/i32" as *
#import "core/test" as *
#import "core/result" as *

fn put %fn ByteBuilder fn i32 ByteBuilder \out\value:
    unwrap_ok push out value

fn head %fn i32 ByteBuilder \code:
    byte_builder_empty |> put 0x82 |> put 6 |> put code

fn source %fn i32 ByteBuf \size:
    let mut out unwrap_ok byte_builder_with_capacity size
    let mut left size
    while ge left 32:
        do:
            set out unwrap_ok push out "0123456789abcdef0123456789abcdef"
            set left sub left 32
    while gt left 0:
        do:
            set out put out left
            set left sub left 1
    unwrap_ok finish out

fn check %fn i32 fn ByteBuilder unit \n\expected:
    let prefix unwrap_ok finish expected
    let start buf::len &prefix
    let data source n
    let wire unwrap_ok ndf::encode &data
    assert_eq add start n buf::len &wire
    assert_eq add start n unwrap_ok ndf::encoded_len n
    let mut i 0
    while lt i start:
        do:
            assert_eq buf::byte_at_or &prefix i -1 buf::byte_at_or &wire i -2
            set i add i 1
    buf::free prefix
    let range unwrap_ok ndf::inspect &wire
    assert_eq start range.start
    assert_eq add start n range.end
    let decoded unwrap_ok ndf::decode &wire
    buf::free wire
    assert buf::eq &data &decoded
    buf::free data
    buf::free decoded

fn main %fn void i32 \void:
    check 0 head 0x40
    check 23 head 0x57
    check 24 put head 0x58 0x18
    check 255 put head 0x58 0xff
    check 256 put put head 0x59 1 0
    check 65535 put put head 0x59 0xff 0xff
    let large head 0x5a |> put 0 |> put 1 |> put 0 |> put 0
    check 65536 large
    1
```

## 形式の誤り、入力の不足、余剰データを区別する

配列長とタグにも最短表現を要求する。タグ 5 の空文字列は NDF/1 の `Text` として有効である。`Bytes` 専用の読み込み口ではこのタグを拒否する。すべての失敗例で入力の所有権を維持する。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/encoding/ndf/bytes" as ndf
#import "alloc/encoding/ndf/bytes" as { NdfBytesError }
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuilder" as *
#import "core/test" as *
#import "core/result" as *

fn put %fn ByteBuilder fn i32 ByteBuilder \out\value:
    unwrap_ok push out value

fn pair %fn i32 fn i32 ByteBuilder \a\b:
    byte_builder_empty |> put a |> put b

fn head %fn i32 ByteBuilder \code:
    pair 0x82 6 |> put code

fn reject %fn ByteBuilder NdfBytesError \out:
    let wire unwrap_ok finish out
    let size buf::len &wire
    let error unwrap_err ndf::inspect &wire
    match ndf::decode &wire:
        Result::Ok data:
            buf::free data
            assert false
        Result::Err _: unit
    assert_eq size buf::len &wire
    buf::free wire
    error

fn short %fn i32 fn ByteBuilder unit \position\out:
    match reject out:
        NdfBytesError::UnexpectedEnd at: assert_eq position at
        _: assert false

fn invalid %fn i32 fn ByteBuilder unit \position\out:
    match reject out:
        NdfBytesError::InvalidType at: assert_eq position at
        _: assert false

fn redundant %fn i32 fn ByteBuilder unit \position\out:
    match reject out:
        NdfBytesError::NonCanonical at: assert_eq position at
        _: assert false

fn main %fn void i32 \void:
    short 0 byte_builder_empty
    short 1 put byte_builder_empty 0x82
    short 2 pair 0x82 6
    short 3 head 0x41
    short 4 put head 0x42 0
    short 3 head 0x58
    short 4 put head 0x59 1
    short 6 put put put head 0x5a 0 1 0
    invalid 0 pair 0x9f 0xff
    invalid 0 pair 0xa0 6
    invalid 1 pair 0x82 0xc6
    invalid 2 head 0x60
    invalid 2 head 0x5c
    invalid 2 put head 0x5f 0xff
    match reject pair 0x81 6:
        NdfBytesError::InvalidLength at: assert_eq 0 at
        _: assert false
    match reject put pair 0x82 5 0x60:
        NdfBytesError::InvalidTag at: assert_eq 1 at
        _: assert false
    redundant 0 put put pair 0x98 2 6 0x40
    redundant 1 put put pair 0x82 0x18 6 0x40
    redundant 2 put head 0x58 0
    redundant 2 put head 0x58 23
    redundant 2 put put head 0x59 0 255
    let extra head 0x5a |> put 0 |> put 0 |> put 255 |> put 255
    redundant 2 extra
    let two head 0x40 |> put 0x82 |> put 6 |> put 0x40
    match reject two:
        NdfBytesError::TrailingData at: assert_eq 3 at
        _: assert false
    1
```

## 全長の上限と 64 ビット長

内容が 2147483640 バイトのとき、7 バイトのヘッダを含む全長が `i32` の最大値になる。ヘッダだけを与え、不足と上限超過の診断を区別する。8 バイトで表す長さは、上位 4 バイトがゼロなら非最短であり、非ゼロなら容量を超える。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/encoding/ndf/bytes" as ndf
#import "alloc/encoding/ndf/bytes" as { NdfBytesError }
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuilder" as *
#import "core/test" as *
#import "core/result" as *

fn put %fn ByteBuilder fn i32 ByteBuilder \out\value:
    unwrap_ok push out value

fn head %fn i32 ByteBuilder \code:
    byte_builder_empty |> put 0x82 |> put 6 |> put code

fn word %fn ByteBuilder fn i32 fn i32 fn i32 fn i32 ByteBuilder \out\a\b\c\d:
    out |> put a |> put b |> put c |> put d

fn reject %fn ByteBuilder NdfBytesError \out:
    let wire unwrap_ok finish out
    let error unwrap_err ndf::inspect &wire
    buf::free wire
    error

fn exceeds %fn NdfBytesError unit \error:
    match error:
        NdfBytesError::TooLarge at: assert_eq 2 at
        _: assert false

fn main %fn void i32 \void:
    match unwrap_err ndf::encoded_len -1:
        NdfBytesError::InvalidLength at: assert_eq 2 at
        _: assert false
    assert_eq 2147483647 unwrap_ok ndf::encoded_len 2147483640
    exceeds unwrap_err ndf::encoded_len 2147483641
    exceeds unwrap_err ndf::encoded_len 2147483647
    match reject word head 0x5a 0x7f 0xff 0xff 0xf8:
        NdfBytesError::UnexpectedEnd at: assert_eq 7 at
        _: assert false
    exceeds reject word head 0x5a 0x7f 0xff 0xff 0xf9
    exceeds reject word head 0x5a 0x80 0 0 0
    let small head 0x5b |> word 0 0 0 0 |> word 255 255 255 255
    match reject small:
        NdfBytesError::NonCanonical at: assert_eq 2 at
        _: assert false
    let large head 0x5b |> word 0 0 0 1 |> word 0 0 0 0
    exceeds reject large
    let cut head 0x5b |> word 0 0 0 1 |> put 0 |> put 0 |> put 0
    match reject cut:
        NdfBytesError::UnexpectedEnd at: assert_eq 10 at
        _: assert false
    1
```
